use crate::{AsyncPage, Command, Document, DocumentRead, Error, Mode, decode};
use std::marker::PhantomData;
pub struct ReadOptions<M> {
    page: AsyncPage,
    url: String,
    required: Vec<String>,
    ms: u32,
    mode: PhantomData<M>,
}
impl<M: Mode> ReadOptions<M> {
    pub(crate) fn new(page: AsyncPage, url: &str) -> Self {
        Self {
            page,
            url: url.into(),
            required: Vec::new(),
            ms: 0,
            mode: PhantomData,
        }
    }
    pub fn require(mut self, text: &str) -> Self {
        self.required.push(text.into());
        self
    }
    pub fn timeout_secs(mut self, seconds: u32) -> Self {
        self.ms = seconds.saturating_mul(1000);
        self
    }
    pub fn send(self) -> M::Output<Document> {
        // Native load completion can precede readyState=complete with an iframe.
        // Keep the readiness barrier and extraction inside the same owner command.
        let snapshot = format!(
            r#"(()=>{{
            const sample=()=>({});
            if (document.readyState==="complete") return sample();
            return new Promise(resolve=>{{
                const done=()=>{{
                    if(document.readyState==="complete"){{
                        document.removeEventListener("readystatechange",done);
                        resolve(sample());
                    }}
                }};
                document.addEventListener("readystatechange",done);
                done();
            }});
        }})()"#,
            include_str!("document.js")
        );
        let command = Command::read(self.url, snapshot, self.required);
        M::finish(self.page.request(command, self.ms).map(|value| {
            let read: DocumentRead = decode(value)?;
            read.document
                .ok_or_else(|| Error::page(read.outcome, read.nav.status))
        }))
    }
}
