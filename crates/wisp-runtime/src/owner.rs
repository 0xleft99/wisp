//! Local cooperative scheduling. The future owns its page until the command finishes:
//! no mutex across an await, no concurrent commands in a document, no JS replay.
use super::*;
use std::collections::VecDeque;
use wisp_servo::perf;

type Action<'a> = Pin<Box<dyn Future<Output = (Entry, Result<Output>)> + 'a>>;
struct Running<'a> {
    activity: wisp_servo::Activity,
    due: Instant,
    cancel: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<Output>>,
    action: Action<'a>,
}

pub(super) fn serve(host: &Host, config: Config, rx: mpsc::Receiver<Job>) {
    let mut pages = HashMap::<PageId, Entry>::new();
    let mut active = HashMap::<PageId, Running<'_>>::new();
    let mut pending = VecDeque::<Job>::new();
    let mut next = 0;
    let mut order = VecDeque::new();
    let mut cx = Context::from_waker(Waker::noop());
    'owner: loop {
        if host.spin().is_err() {
            break;
        }
        pages.retain(|_, p| {
            p.lease.strong_count() > 0 && p.tab.as_ref().is_none_or(|t| t.refresh(host).is_ok())
        });

        while pending.len() + active.len() < 256 {
            match rx.try_recv() {
                Ok(job) => pending.push_back(job),
                Err(mpsc::TryRecvError::Disconnected) => break 'owner,
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        let full = pending.len() + active.len() == 256;
        // Creating a software renderer is synchronous. Interleave bounded
        // start bursts with native event delivery and existing pages. This
        // is not a ceiling on active views or in-flight requests.
        let mut cold_slots = 2;
        let mut deferred = false;
        // Skip blocked pages, preserving FIFO within each one. Check expiry even
        // behind a long operation, so a queued request cannot outlive its budget.
        for _ in 0..pending.len() {
            let job = pending.pop_front().unwrap();
            if job.reply.is_closed() {
                continue;
            }
            if Instant::now() >= job.deadline {
                let _ = job
                    .reply
                    .send(Err(Error::new(ErrorKind::Timeout, "expired in queue")));
                continue;
            }
            if active.contains_key(&job.page) {
                host.arm(job.deadline);
                pending.push_back(job);
                continue;
            }
            if pages.get(&job.page).is_some_and(|p| p.tab.is_none()) {
                // Defer close as well: it must never pass the first open.
                if cold_slots == 0 {
                    pending.push_back(job);
                    deferred = true;
                    continue;
                }
                if !matches!(job.cmd, Command::Close) {
                    cold_slots -= 1;
                }
            }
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
                            activity: Default::default(),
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
                        let activity = page.activity.clone();
                        order.push_back(id);
                        let action = Box::pin(async move {
                            let result = dispatch(host, &mut page, config, cmd, job.deadline).await;
                            (page, result)
                        });
                        active.insert(
                            id,
                            Running {
                                activity,
                                due: Instant::now(),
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
        // One poll per ready page, round-robin. A wake for view A is not
        // evidence that every other view has received its JS result.
        let mut completed = false;
        for _ in 0..order.len() {
            let id = order.pop_front().expect("active queue");
            let running = active.get_mut(&id).expect("active page");
            if !running.activity.take()
                && running.due > Instant::now()
                && !running.cancel.load(Ordering::Acquire)
            {
                perf::add("poll_skips", 1);
                host.arm(running.due);
                order.push_back(id);
                continue;
            }
            perf::add("active_polls", 1);
            host.cancellation(Some(running.cancel.clone()));
            let (poll, due) = host.scoped_alarm(|| running.action.as_mut().poll(&mut cx));
            host.cancellation(None);
            match poll {
                Poll::Pending => {
                    // Until/evaluate/paint always register a deadline. An unarmed
                    // yield must be retried rather than sleeping indefinitely.
                    running.due = due.unwrap_or_else(Instant::now);
                    host.arm(running.due);
                    order.push_back(id);
                }
                Poll::Ready((page, result)) => {
                    if !page.invalid {
                        pages.insert(id, page);
                    }
                    let finished = active.remove(&id).unwrap();
                    let _ = finished.reply.send(result);
                    completed = true;
                }
            }
        }
        if !order.is_empty() {
            order.rotate_left(1);
        }
        let delay = host.next_delay();
        // Refill if the queue was saturated or an earlier command released
        // a same-page successor. Otherwise a new job signals the wake channel.
        if deferred {
            perf::add("start_yields", 1);
        }
        if !(deferred
            || delay.is_zero()
            || (completed && !pending.is_empty())
            || (full && active.len() + pending.len() < 256))
        {
            host.park(delay);
        }
    }
    drop(rx);
    drop(active);
    drop(pages);
    let _ = host.spin();
}
