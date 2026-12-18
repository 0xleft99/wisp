use crate::{AsyncBrowser, AsyncPage, Browser, Document, Page, Result, Task};
use futures_util::{StreamExt, stream};
use std::future::Future;
pub struct Batch<B> {
    browser: B,
    urls: Vec<String>,
    limit: usize,
}

impl<B> Batch<B> {
    pub fn concurrency(mut self, n: usize) -> Self {
        self.limit = n.clamp(1, 64);
        self
    }
}

impl Browser {
    pub fn batch(&self, urls: impl IntoIterator<Item = impl AsRef<str>>) -> Batch<&Browser> {
        Batch {
            browser: self,
            urls: urls.into_iter().map(|s| s.as_ref().to_owned()).collect(),
            limit: 1,
        }
    }
    pub fn read_many(
        &self,
        urls: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Vec<Result<Document>>> {
        self.batch(urls).run(|p, url| p.read(url))
    }
}
impl Batch<&Browser> {
    pub fn run<T: Send>(
        &self,
        job: impl Fn(&Page, &str) -> Result<T> + Sync,
    ) -> Result<Vec<Result<T>>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let cursor = AtomicUsize::new(0);
        let run_one = |url: &str| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let page = self.browser.new_page()?;
                let result = job(&page, url);
                let _ = page.close();
                result
            }))
            .unwrap_or_else(|_| {
                Err(crate::Error::new(
                    crate::ErrorKind::Internal,
                    "batch worker panic",
                ))
            })
        };
        let mut ordered: Vec<_> = (0..self.urls.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            for _ in 0..self.limit.min(self.urls.len()) {
                let tx = tx.clone();
                let cursor = &cursor;
                let run_one = &run_one;
                scope.spawn(move || {
                    loop {
                        let index = cursor.fetch_add(1, Ordering::Relaxed);
                        let Some(url) = self.urls.get(index) else {
                            break;
                        };
                        if tx.send((index, run_one(url))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            for (index, result) in rx {
                ordered[index] = Some(result);
            }
        });
        ordered
            .into_iter()
            .map(|slot| {
                slot.ok_or_else(|| {
                    crate::Error::new(crate::ErrorKind::Internal, "batch worker lost")
                })
            })
            .collect()
    }
}
impl AsyncBrowser {
    pub fn batch(&self, urls: impl IntoIterator<Item = impl AsRef<str>>) -> Batch<AsyncBrowser> {
        Batch {
            browser: self.clone(),
            urls: urls.into_iter().map(|s| s.as_ref().to_owned()).collect(),
            limit: 4,
        }
    }
    pub fn read_many(
        &self,
        urls: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Task<Vec<Result<Document>>> {
        self.batch(urls)
            .run(|page, url| async move { page.read(&url).await })
    }
}
impl Batch<AsyncBrowser> {
    pub fn run<T: Send + 'static, Fut: Future<Output = Result<T>> + Send + 'static>(
        self,
        job: impl Fn(AsyncPage, String) -> Fut + Send + Sync + 'static,
    ) -> Task<Vec<Result<T>>> {
        Task::new(async move {
            let mut results = stream::iter(self.urls.into_iter().enumerate())
                .map(|(index, url)| {
                    let pending = self.browser.new_page();
                    let job = &job;
                    async move {
                        let result = match pending.await {
                            Ok(page) => {
                                let result = job(page.clone(), url).await;
                                let _ = page.close().await;
                                result
                            }
                            Err(error) => Err(error),
                        };
                        (index, result)
                    }
                })
                .buffer_unordered(self.limit)
                .collect::<Vec<_>>()
                .await;
            results.sort_unstable_by_key(|(index, _)| *index);
            Ok(results.into_iter().map(|(_, v)| v).collect())
        })
    }
}
