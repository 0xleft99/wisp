use crate::*;
use std::marker::PhantomData;

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Link {
    pub text: String,
    pub href: String,
}

impl BrowserBuilder {
    pub fn timeout_secs(self, seconds: u64) -> Self {
        self.timeout(Duration::from_secs(seconds))
    }
}
impl Browser {
    pub fn open_page(&self, url: &str) -> Result<Page> {
        let page = self.new_page()?;
        page.open(url)?;
        Ok(page)
    }
}
impl AsyncBrowser {
    pub fn open_page(&self, url: &str) -> Task<AsyncPage> {
        let pending = self.new_page();
        let url = url.to_owned();
        Task::new(async move {
            let page = pending.await?;
            page.open(&url).await?;
            Ok(page)
        })
    }
    pub fn page_count(&self) -> Task<usize> {
        self.request(Command::Count, 0).map(decode)
    }
    pub fn capabilities(&self) -> Capabilities {
        capabilities()
    }
}
pub(crate) fn capabilities() -> Capabilities {
    Capabilities {
        javascript: true,
        layout: true,
        trusted_input: true,
        response_headers: false,
        protocol: false,
    }
}
impl AsyncPage {
    pub fn id(&self) -> PageId {
        self.0.id()
    }
    fn view(&self) -> AsyncPage {
        self.clone()
    }
    pub fn find_all(&self, sel: &str) -> Task<Vec<Element>> {
        self.evaluate(&format!("Array.from(document.querySelectorAll({}),e=>[e.innerText||'',Object.fromEntries(Array.from(e.attributes,a=>[a.name,a.value]))])",json!(sel)))
    }
    pub fn session(&self) -> AsyncSession {
        AsyncSession(self.clone())
    }
}
impl Page {
    fn view(&self) -> AsyncPage {
        self.as_async()
    }
}
pub struct AsyncSession(AsyncPage);
impl AsyncSession {
    pub fn get(&self, url: &str) -> Task<Response> {
        self.0.http().get(url).send()
    }
    pub fn cookies(&self) -> Task<String> {
        self.0.evaluate("document.cookie")
    }
    pub fn set_cookie(&self, value: &str) -> Task<()> {
        self.0
            .evaluate(&format!("void(document.cookie={})", json!(value)))
    }
    pub fn set_storage(&self, k: &str, v: &str) -> Task<()> {
        self.0.local_storage().set(k, v)
    }
    pub fn storage(&self, k: &str) -> Task<Option<String>> {
        self.0.local_storage().get(k)
    }
}

macro_rules! common {
    ($page:ty,$m:ty,$out:ident) => {
        impl $page {
            pub fn wait(&self) -> Wait<$m> {
                Wait::new(self.view())
            }
            pub fn http(&self) -> Http<$m> {
                Http(self.view(), PhantomData)
            }
            pub fn cookies(&self) -> Cookies<$m> {
                Cookies(self.view(), PhantomData)
            }
            pub fn local_storage(&self) -> Storage<$m> {
                Storage(self.view(), "localStorage", PhantomData)
            }
            pub fn session_storage(&self) -> Storage<$m> {
                Storage(self.view(), "sessionStorage", PhantomData)
            }
            pub fn capture(&self) -> Capture<$m> {
                Capture::new(self.view())
            }
            pub fn snapshot(&self) -> $out<Snapshot<$m>> {
                self.capture().text().markdown().semantic().snapshot()
            }
            pub fn extract(&self, root: &str) -> Extraction<$m> {
                Extraction::new(self.view(), root)
            }
            pub fn select<T: Extract>(&self) -> $out<T> {
                Extraction::<$m>::typed::<T>(self.view()).select::<T>()
            }
            pub fn select_all<T: Extract>(&self) -> $out<Vec<T>> {
                Extraction::<$m>::typed::<T>(self.view()).select_all::<T>()
            }
            pub fn read_options(&self, url: &str) -> ReadOptions<$m> {
                ReadOptions::new(self.view(), url)
            }
            pub fn read(&self, url: &str) -> $out<Document> {
                self.read_options(url).send()
            }
            pub fn read_when(
                &self,
                url: &str,
                required: impl IntoIterator<Item = impl AsRef<str>>,
            ) -> $out<Document> {
                required
                    .into_iter()
                    .fold(self.read_options(url), |o, t| o.require(t.as_ref()))
                    .send()
            }
            pub fn js<T: DeserializeOwned + 'static>(&self, s: &str) -> $out<T> {
                self.evaluate(s)
            }
            pub fn call<T: DeserializeOwned + 'static>(
                &self,
                function: &str,
                args: impl serde::Serialize,
            ) -> $out<T> {
                match serde_json::to_string(&args) {
                    Ok(data) => {
                        self.evaluate(&format!("({function})(JSON.parse({}))", json!(data)))
                    }
                    Err(e) => <$m>::finish(Task::new(async move {
                        Err(Error::new(ErrorKind::Invalid, e.to_string()))
                    })),
                }
            }
            pub fn fill_form(
                &self,
                fields: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
            ) -> $out<()> {
                let fields: Vec<_> = fields
                    .into_iter()
                    .map(|(s, v)| (s.as_ref().to_owned(), v.as_ref().to_owned()))
                    .collect();
                let page = self.view();
                <$m>::finish(Task::new(async move {
                    for (s, v) in fields {
                        page.fill(&s, &v).await?;
                    }
                    Ok(())
                }))
            }
        }
    };
}
common!(Page, Blocking, Result);
common!(AsyncPage, Deferred, Task);

impl Browser {
    /// Start an independent browser store with a trusted local worker executable.
    pub fn new_context(&self, path: impl AsRef<std::path::Path>) -> Result<Browser> {
        self.0.context(path.as_ref().to_owned()).block()
    }
}
impl AsyncBrowser {
    pub fn new_context(&self, path: impl AsRef<std::path::Path>) -> Task<AsyncBrowser> {
        self.0
            .0
            .context(path.as_ref().to_owned())
            .map(|b| Ok(AsyncBrowser(b.as_async())))
    }
}
impl Page {
    fn context(&self, path: std::path::PathBuf) -> Task<Browser> {
        let runtime = self.runtime.clone();
        Task::new(async move { Ok(Browser(Page::create(runtime.context(path).await?).await?)) })
    }
}
