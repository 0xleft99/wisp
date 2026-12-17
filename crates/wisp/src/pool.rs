//! Bounded independent Servo processes for CPU-heavy, session-independent reads.
use crate::{
    AsyncBrowser, Blocking, Browser, Deferred, Document, Error, ErrorKind, Mode, Result, Task,
};
use futures_util::{StreamExt, stream};
use std::{
    marker::PhantomData,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

/// One persistent browser store per trusted local worker. Different tasks may
/// run in different stores. Use a separate pool for each trust boundary.
pub struct WorkerPool<M> {
    workers: Vec<AsyncBrowser>,
    mode: PhantomData<M>,
}

impl Browser {
    pub fn worker_pool(
        &self,
        path: impl AsRef<Path>,
        count: usize,
    ) -> Result<WorkerPool<Blocking>> {
        WorkerPool::start(AsyncBrowser(self.0.as_async()), path.as_ref(), count).block()
    }
}
impl AsyncBrowser {
    pub fn worker_pool(&self, path: impl AsRef<Path>, count: usize) -> Task<WorkerPool<Deferred>> {
        WorkerPool::start(self.clone(), path.as_ref(), count)
    }
}
impl<M: Mode> WorkerPool<M> {
    fn start(browser: AsyncBrowser, path: &Path, count: usize) -> Task<Self> {
        let path = path.to_owned();
        Task::new(async move {
            if !(1..=16).contains(&count) {
                return Err(Error::new(ErrorKind::Invalid, "expected 1..=16 workers"));
            }
            // Bound simultaneous process starts; drop already started workers
            // on failure. Each process owns its own Servo and session.
            let mut starts = stream::iter(0..count)
                .map(|_| browser.new_context(&path))
                .buffer_unordered(4);
            let mut workers = Vec::with_capacity(count);
            while let Some(worker) = starts.next().await {
                workers.push(worker?);
            }
            Ok(Self {
                workers,
                mode: PhantomData,
            })
        })
    }

    pub fn worker_count(&self) -> usize {
        self.workers.len()
    }

    /// Return one result per input, in order. No replay or session transfer.
    pub fn read_many(
        &self,
        urls: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> M::Output<Vec<Result<Document>>> {
        let urls: Vec<String> = urls.into_iter().map(|u| u.as_ref().to_owned()).collect();
        let workers = self.workers.clone();
        M::finish(Task::new(async move {
            let cursor = AtomicUsize::new(0);
            let mut ordered: Vec<_> = (0..urls.len()).map(|_| None).collect();
            let count = workers.len();
            let mut tasks = stream::iter(workers)
                .map(|worker| {
                    let cursor = &cursor;
                    let urls = &urls;
                    async move {
                        let mut done = Vec::new();
                        loop {
                            let i = cursor.fetch_add(1, Ordering::Relaxed);
                            let Some(url) = urls.get(i) else { break };
                            let result = match worker.new_page().await {
                                Ok(page) => {
                                    let read = page
                                        .passive_read(url, &[], crate::read::ready_snapshot())
                                        .await;
                                    let _ = page.close().await;
                                    read.and_then(|r| {
                                        r.document
                                            .ok_or_else(|| Error::page(r.outcome, r.nav.status))
                                    })
                                }
                                Err(e) => Err(e),
                            };
                            done.push((i, result));
                        }
                        done
                    }
                })
                .buffer_unordered(count);
            while let Some(items) = tasks.next().await {
                for (index, result) in items {
                    ordered[index] = Some(result);
                }
            }
            ordered
                .into_iter()
                .map(|item| {
                    item.ok_or_else(|| Error::new(ErrorKind::Internal, "missing worker result"))
                })
                .collect()
        }))
    }
}
