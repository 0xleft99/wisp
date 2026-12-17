//! Local cooperative scheduling. The future owns its page until the command finishes:
//! no mutex across an await, no concurrent commands in a document, no JS replay.
use super::*;
use std::collections::VecDeque;
use wisp_servo::perf;

type Action<'a> = Pin<Box<dyn Future<Output = (Entry, Result<Output>)> + 'a>>;
struct Running<'a> {
    cancel: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<Output>>,
    action: Action<'a>,
}

pub(super) fn serve(host: &Host, config: Config, rx: mpsc::Receiver<Job>) {
    let mut pages = HashMap::<PageId, Entry>::new();
    let mut active = HashMap::<PageId, Running<'_>>::new();
    let mut pending = VecDeque::<Job>::new();
    let mut next = 0;
    let mut cx = Context::from_waker(Waker::noop());
    'owner: loop {
        if host.spin().is_err() {
            break;
        }
        pages.retain(|_, p| {
            p.lease.strong_count() > 0 && p.tab.as_ref().is_none_or(|t| t.refresh(host).is_ok())
        });
        let mut progress = false;
        while pending.len() + active.len() < 256 {
            match rx.try_recv() {
                Ok(job) => pending.push_back(job),
                Err(mpsc::TryRecvError::Disconnected) => break 'owner,
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        // Skip blocked pages, preserving FIFO within each one. Check expiry even
        // behind a long operation, so a queued request cannot outlive its budget.
        for _ in 0..pending.len() {
            let job = pending.pop_front().unwrap();
            if job.reply.is_closed() {
                progress = true;
                continue;
            }
            if Instant::now() >= job.deadline {
                let _ = job
                    .reply
                    .send(Err(Error::new(ErrorKind::Timeout, "expired in queue")));
                progress = true;
                continue;
            }
            if active.contains_key(&job.page) {
                host.arm(job.deadline);
                pending.push_back(job);
                continue;
            }
            progress = true;
            perf::add("commands", 1);
            if let Some(t) = job.queued {
                perf::add("queue_us", t.elapsed().as_micros() as u64);
            }
            let id = job.page;
            let result = match job.cmd {
                Command::Initialize(_) => {
                    Err(Error::new(ErrorKind::Invalid, "already initialized"))
                }
                Command::Count => Ok(Output::Json((pages.len() + active.len()).into())),
                Command::Create(lease) => {
                    next += 1;
                    pages.insert(
                        PageId(next),
                        Entry {
                            lease,
                            tab: None,
                            interrupted_read: false,
                            invalid: false,
                        },
                    );
                    Ok(Output::Json(Value::from(next)))
                }
                Command::Close => pages
                    .remove(&id)
                    .map(|_| Output::Json(Value::Null))
                    .ok_or_else(closed),
                cmd => {
                    if let Some(mut page) = pages.remove(&id) {
                        let action = Box::pin(async move {
                            let result = dispatch(host, &mut page, config, cmd, job.deadline).await;
                            (page, result)
                        });
                        active.insert(
                            id,
                            Running {
                                action,
                                reply: job.reply,
                                cancel: job.cancel,
                            },
                        );
                        continue;
                    }
                    Err(closed())
                }
            };
            let _ = job.reply.send(result);
        }
        perf::peak("active_pages", active.len() as u64);
        // Each pending future arms a timer or awaits an engine wake. Poll once
        // per turn, including cancelled tasks so they can release result slots.
        let mut completed = Vec::new();
        for (id, running) in &mut active {
            host.cancellation(Some(running.cancel.clone()));
            let poll = running.action.as_mut().poll(&mut cx);
            host.cancellation(None);
            if let Poll::Ready((page, result)) = poll {
                if !page.invalid {
                    pages.insert(*id, page);
                }
                completed.push((*id, result));
            }
        }
        for (id, result) in completed {
            let finished = active.remove(&id).unwrap();
            let _ = finished.reply.send(result);
            progress = true;
        }
        let delay = host.next_delay();
        if !progress && !delay.is_zero() {
            host.park(delay);
        }
    }
    drop(rx);
    drop(active);
    drop(pages);
    let _ = host.spin();
}
