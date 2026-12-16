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
        let mut results = Vec::with_capacity(self.urls.len());
        for chunk in self.urls.chunks(self.limit) {
            std::thread::scope(|scope| {
                let tasks = chunk
                    .iter()
                    .map(|url| {
                        scope.spawn(|| {
                            let page = self.browser.new_page()?;
                            let result = job(&page, url);
                            let _ = page.close();
                            result
                        })
                    })
                    .collect::<Vec<_>>();
                for task in tasks {
                    results.push(task.join().unwrap_or_else(|_| {
                        Err(crate::Error::new(
                            crate::ErrorKind::Internal,
                            "batch worker panic",
                        ))
                    }));
                }
            });
        }
        Ok(results)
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
            Ok(stream::iter(self.urls)
                .map(|url| {
                    let pending = self.browser.new_page();
                    let job = &job;
                    async move {
                        let page = pending.await?;
                        let result = job(page.clone(), url).await;
                        let _ = page.close().await;
                        result
                    }
                })
                .buffered(self.limit)
                .collect()
                .await)
        })
    }
}
