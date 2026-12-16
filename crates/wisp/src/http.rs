use crate::{AsyncPage, Command, Error, ErrorKind, Mode, Response, Task, decode, json};
use serde::{Serialize, de::DeserializeOwned};
use std::{marker::PhantomData, time::Duration};

pub struct Http<M>(pub(crate) AsyncPage, pub(crate) PhantomData<M>);

macro_rules! methods{
    ($($name:ident=>$verb:literal),*)=>{
        $(pub fn $name(&self,url:&str)->Request<M>{self.request($verb,url)})*
    }
}
impl<M: Mode> Http<M> {
    methods!(get=>"GET",post=>"POST",put=>"PUT",patch=>"PATCH",delete=>"DELETE",head=>"HEAD");
    fn request(&self, method: &'static str, url: &str) -> Request<M> {
        Request {
            page: self.0.clone(),
            method,
            url: url.into(),
            headers: Vec::new(),
            query: String::new(),
            body: None,
            content_type: None,
            timeout_ms: 0,
            failed: None,
            mode: PhantomData,
        }
    }
    pub fn get_json<T: DeserializeOwned + 'static>(&self, url: &str) -> M::Output<T> {
        M::finish(
            self.get(url)
                .dispatch()
                .map(|response| response.error_for_status()?.json()),
        )
    }
}

#[must_use = "call send to start the request"]
pub struct Request<M> {
    page: AsyncPage,
    method: &'static str,
    url: String,
    headers: Vec<(String, String)>,
    query: String,
    body: Option<String>,
    content_type: Option<&'static str>,
    timeout_ms: u32,
    failed: Option<Error>,
    mode: PhantomData<M>,
}
impl<M: Mode> Request<M> {
    pub fn header(mut self, k: &str, v: &str) -> Self {
        self.headers.push((k.into(), v.into()));
        self
    }
    pub fn headers(
        mut self,
        headers: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
    ) -> Self {
        for (key, val) in headers {
            self = self.header(key.as_ref(), val.as_ref());
        }
        self
    }
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout_ms = d.as_millis().clamp(1, 3_600_000) as u32;
        self
    }
    pub fn timeout_secs(self, n: u64) -> Self {
        self.timeout(Duration::from_secs(n))
    }
    pub fn body(mut self, s: impl Into<String>) -> Self {
        self.body = Some(s.into());
        self.content_type = None;
        self
    }
    pub fn json(mut self, v: &impl Serialize) -> Self {
        match serde_json::to_string(v) {
            Ok(s) => {
                self.body = Some(s);
                self.content_type = Some("application/json");
            }
            Err(e) => self.failed = Some(Error::new(ErrorKind::Invalid, e.to_string())),
        }
        self
    }
    pub fn query(mut self, v: &impl Serialize) -> Self {
        match serde_urlencoded::to_string(v) {
            Ok(s) => {
                if !self.query.is_empty() {
                    self.query.push('&');
                }
                self.query.push_str(&s);
            }
            Err(e) => self.failed = Some(Error::new(ErrorKind::Invalid, e.to_string())),
        }
        self
    }
    pub fn form(mut self, v: &impl Serialize) -> Self {
        match serde_urlencoded::to_string(v) {
            Ok(s) => {
                self.body = Some(s);
                self.content_type = Some("application/x-www-form-urlencoded");
            }
            Err(e) => self.failed = Some(Error::new(ErrorKind::Invalid, e.to_string())),
        }
        self
    }
    fn dispatch(self) -> Task<Response> {
        if let Some(err) = self.failed {
            return Task::new(async move { Err(err) });
        }
        let ms = if self.timeout_ms == 0 {
            self.page.0.runtime.timeout().as_millis().max(1) as u32
        } else {
            self.timeout_ms
        };
        let args = json!([
            self.url,
            self.method,
            self.headers,
            self.query,
            self.body,
            self.content_type,
            ms
        ]);
        let expr = format!("({})({args})", include_str!("http.js"));
        self.page.request(Command::Evaluate(expr), ms).map(|v| {
            if v.is_null() {
                return Err(Error::new(ErrorKind::Timeout, "fetch timeout"));
            }
            decode(v)
        })
    }
    pub fn send(self) -> M::Output<Response> {
        M::finish(self.dispatch())
    }
}
