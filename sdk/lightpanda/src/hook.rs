use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::{Browser, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    Glob,
    Regex,
    Exact,
}

impl MatchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Glob => "glob",
            Self::Regex => "regex",
            Self::Exact => "exact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Document,
    Xhr,
    Fetch,
    Script,
    Image,
    Stylesheet,
    All,
}

impl Resource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Xhr => "xhr",
            Self::Fetch => "fetch",
            Self::Script => "script",
            Self::Image => "image",
            Self::Stylesheet => "stylesheet",
            Self::All => "*",
        }
    }
}

impl From<Resource> for String {
    fn from(r: Resource) -> Self {
        r.as_str().into()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookAction {
    Listen,
    Modify,
    Fulfill,
    Pause,
    Abort,
}

impl HookAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Listen => "listen",
            Self::Modify => "modify",
            Self::Fulfill => "fulfill",
            Self::Pause => "pause",
            Self::Abort => "abort",
        }
    }
}

/// Typed XHR/fetch hook. Build it, then `page.add(&hook)` or chain `.add()`
/// on `page.hook(url)`.
#[derive(Clone, Debug)]
pub struct Hook {
    pub url: String,
    pub match_kind: MatchKind,
    pub flags: String,
    pub resource: String,
    pub method: Option<String>,
    pub action: HookAction,
    pub set_url: Option<String>,
    pub set_method: Option<String>,
    pub set_headers: BTreeMap<String, String>,
    pub add_headers: BTreeMap<String, String>,
    pub set_body: Option<String>,
    pub status: u16,
    pub response_headers: BTreeMap<String, String>,
    pub body: Option<String>,
}

impl Hook {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            match_kind: MatchKind::Glob,
            flags: String::new(),
            resource: String::new(),
            method: None,
            action: HookAction::Listen,
            set_url: None,
            set_method: None,
            set_headers: BTreeMap::new(),
            add_headers: BTreeMap::new(),
            set_body: None,
            status: 200,
            response_headers: BTreeMap::new(),
            body: None,
        }
    }

    pub fn listen(url: impl Into<String>) -> Self {
        Self::new(url)
    }

    pub fn pause(url: impl Into<String>) -> Self {
        Self::new(url).action_pause()
    }

    pub fn abort(url: impl Into<String>) -> Self {
        Self::new(url).action_abort()
    }

    pub fn glob(mut self) -> Self {
        self.match_kind = MatchKind::Glob;
        self
    }

    pub fn regex(mut self) -> Self {
        self.match_kind = MatchKind::Regex;
        self
    }

    pub fn exact(mut self) -> Self {
        self.match_kind = MatchKind::Exact;
        self
    }

    pub fn flags(mut self, flags: impl Into<String>) -> Self {
        self.flags = flags.into();
        self
    }

    pub fn ignore_case(self) -> Self {
        self.flags("i")
    }

    pub fn resource(mut self, resource: impl Into<String>) -> Self {
        self.resource = resource.into();
        self
    }

    pub fn resources(mut self, items: &[Resource]) -> Self {
        self.resource = items
            .iter()
            .map(|r| r.as_str())
            .collect::<Vec<_>>()
            .join(",");
        self
    }

    pub fn xhr(self) -> Self {
        self.push_res(Resource::Xhr)
    }
    pub fn fetch(self) -> Self {
        self.push_res(Resource::Fetch)
    }
    pub fn document(self) -> Self {
        self.push_res(Resource::Document)
    }

    fn push_res(mut self, r: Resource) -> Self {
        if r == Resource::All || self.resource == "*" {
            self.resource = "*".into();
            return self;
        }
        let part = r.as_str();
        if self.resource.is_empty() {
            self.resource = part.into();
        } else if !self.resource.split(',').any(|s| s.trim() == part) {
            self.resource.push(',');
            self.resource.push_str(part);
        }
        self
    }

    /// Match every HTTP resource type (document, script, image, xhr, fetch, …).
    pub fn all(self) -> Self {
        self.resource("*")
    }

    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.method = Some(method.into());
        self
    }

    pub fn action_listen(mut self) -> Self {
        self.action = HookAction::Listen;
        self
    }

    pub fn action_pause(mut self) -> Self {
        self.action = HookAction::Pause;
        self
    }

    pub fn action_abort(mut self) -> Self {
        self.action = HookAction::Abort;
        self
    }

    pub fn modify(mut self) -> Self {
        self.action = HookAction::Modify;
        self
    }

    pub fn fulfill(mut self, status: u16, body: impl Into<String>) -> Self {
        self.action = HookAction::Fulfill;
        self.status = status;
        self.body = Some(body.into());
        self
    }

    pub fn set_url(mut self, url: impl Into<String>) -> Self {
        self.set_url = Some(url.into());
        self
    }

    pub fn set_method(mut self, method: impl Into<String>) -> Self {
        self.set_method = Some(method.into());
        self
    }

    pub fn set_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.set_headers.insert(name.into(), value.into());
        self
    }

    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.add_headers.insert(name.into(), value.into());
        self
    }

    pub fn set_body(mut self, body: impl Into<String>) -> Self {
        self.set_body = Some(body.into());
        self
    }

    /// Fulfill / fake-response header.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.response_headers.insert(name.into(), value.into());
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    pub fn to_json(&self) -> String {
        let mut m = Map::new();
        m.insert("url".into(), json!(self.url));
        m.insert("action".into(), json!(self.action.as_str()));
        m.insert("match".into(), json!(self.match_kind.as_str()));
        if !self.flags.is_empty() {
            m.insert("flags".into(), json!(self.flags));
        }
        if !self.resource.is_empty() {
            m.insert("resource".into(), json!(self.resource));
        }
        if let Some(method) = &self.method {
            m.insert("method".into(), json!(method));
        }
        if let Some(url) = &self.set_url {
            m.insert("setUrl".into(), json!(url));
        }
        if let Some(method) = &self.set_method {
            m.insert("setMethod".into(), json!(method));
        }
        if !self.set_headers.is_empty() {
            m.insert("setHeaders".into(), map_json(&self.set_headers));
        }
        if !self.add_headers.is_empty() {
            m.insert("addHeaders".into(), map_json(&self.add_headers));
        }
        if let Some(body) = &self.set_body {
            m.insert("setBody".into(), json!(body));
        }
        if self.action == HookAction::Fulfill {
            m.insert("status".into(), json!(self.status));
            if !self.response_headers.is_empty() {
                m.insert("headers".into(), map_json(&self.response_headers));
            }
            if let Some(body) = &self.body {
                m.insert("body".into(), json!(body));
            }
        }
        Value::Object(m).to_string()
    }
}

fn map_json(map: &BTreeMap<String, String>) -> Value {
    let mut out = Map::new();
    for (k, v) in map {
        out.insert(k.clone(), json!(v));
    }
    Value::Object(out)
}

/// Chain on `page.hook(url)` and finish with `.add()`.
pub struct HookBuilder<'a> {
    pub(crate) browser: &'a mut Browser,
    pub(crate) hook: Hook,
}

impl HookBuilder<'_> {
    pub fn glob(mut self) -> Self {
        self.hook = self.hook.glob();
        self
    }
    pub fn regex(mut self) -> Self {
        self.hook = self.hook.regex();
        self
    }
    pub fn exact(mut self) -> Self {
        self.hook = self.hook.exact();
        self
    }
    pub fn flags(mut self, flags: impl Into<String>) -> Self {
        self.hook = self.hook.flags(flags);
        self
    }
    pub fn ignore_case(mut self) -> Self {
        self.hook = self.hook.ignore_case();
        self
    }
    pub fn resource(mut self, resource: impl Into<String>) -> Self {
        self.hook = self.hook.resource(resource);
        self
    }
    pub fn resources(mut self, items: &[Resource]) -> Self {
        self.hook = self.hook.resources(items);
        self
    }
    pub fn xhr(mut self) -> Self {
        self.hook = self.hook.xhr();
        self
    }
    pub fn fetch(mut self) -> Self {
        self.hook = self.hook.fetch();
        self
    }
    pub fn document(mut self) -> Self {
        self.hook = self.hook.document();
        self
    }
    pub fn all(mut self) -> Self {
        self.hook = self.hook.all();
        self
    }
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.hook = self.hook.method(method);
        self
    }
    pub fn listen(mut self) -> Self {
        self.hook = self.hook.action_listen();
        self
    }
    pub fn pause(mut self) -> Self {
        self.hook = self.hook.action_pause();
        self
    }
    pub fn abort(mut self) -> Self {
        self.hook = self.hook.action_abort();
        self
    }
    pub fn modify(mut self) -> Self {
        self.hook = self.hook.modify();
        self
    }
    pub fn fulfill(mut self, status: u16, body: impl Into<String>) -> Self {
        self.hook = self.hook.fulfill(status, body);
        self
    }
    pub fn set_url(mut self, url: impl Into<String>) -> Self {
        self.hook = self.hook.set_url(url);
        self
    }
    pub fn set_method(mut self, method: impl Into<String>) -> Self {
        self.hook = self.hook.set_method(method);
        self
    }
    pub fn set_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.set_header(name, value);
        self
    }
    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.add_header(name, value);
        self
    }
    pub fn set_body(mut self, body: impl Into<String>) -> Self {
        self.hook = self.hook.set_body(body);
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.header(name, value);
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.hook = self.hook.body(body);
        self
    }
    pub fn status(mut self, status: u16) -> Self {
        self.hook = self.hook.status(status);
        self
    }

    pub fn add(self) -> Result<u32> {
        self.browser.add_hook(&self.hook.to_json())
    }
}

/// Patch applied by `page.resume(id)` / `continue_request`.
#[derive(Clone, Debug, Default)]
pub struct Modify {
    pub set_url: Option<String>,
    pub set_method: Option<String>,
    pub set_headers: BTreeMap<String, String>,
    pub add_headers: BTreeMap<String, String>,
    pub set_body: Option<String>,
}

impl Modify {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.set_url = Some(url.into());
        self
    }

    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.set_method = Some(method.into());
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.set_headers.insert(name.into(), value.into());
        self
    }

    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.add_headers.insert(name.into(), value.into());
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.set_body = Some(body.into());
        self
    }

    pub fn to_json(&self) -> String {
        let mut m = Map::new();
        if let Some(url) = &self.set_url {
            m.insert("setUrl".into(), json!(url));
        }
        if let Some(method) = &self.set_method {
            m.insert("setMethod".into(), json!(method));
        }
        if !self.set_headers.is_empty() {
            m.insert("setHeaders".into(), map_json(&self.set_headers));
        }
        if !self.add_headers.is_empty() {
            m.insert("addHeaders".into(), map_json(&self.add_headers));
        }
        if let Some(body) = &self.set_body {
            m.insert("setBody".into(), json!(body));
        }
        Value::Object(m).to_string()
    }

    pub fn is_empty(&self) -> bool {
        self.set_url.is_none()
            && self.set_method.is_none()
            && self.set_headers.is_empty()
            && self.add_headers.is_empty()
            && self.set_body.is_none()
    }
}

pub struct ResumeBuilder<'a> {
    pub(crate) browser: &'a mut Browser,
    pub(crate) id: u32,
    pub(crate) patch: Modify,
}

impl ResumeBuilder<'_> {
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.patch = self.patch.url(url);
        self
    }
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.patch = self.patch.method(method);
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.patch = self.patch.header(name, value);
        self
    }
    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.patch = self.patch.add_header(name, value);
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.patch = self.patch.body(body);
        self
    }
    pub fn send(self) -> Result<()> {
        if self.patch.is_empty() {
            self.browser.continue_request(self.id, None)
        } else {
            let json = self.patch.to_json();
            self.browser.continue_request(self.id, Some(&json))
        }
    }
}

pub struct ReplyBuilder<'a> {
    pub(crate) browser: &'a mut Browser,
    pub(crate) id: u32,
    pub(crate) status: u16,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Option<String>,
}

impl ReplyBuilder<'_> {
    pub fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    pub fn send(self) -> Result<()> {
        let mut m = Map::new();
        m.insert("status".into(), json!(self.status));
        if !self.headers.is_empty() {
            m.insert("headers".into(), map_json(&self.headers));
        }
        if let Some(body) = &self.body {
            m.insert("body".into(), json!(body));
        }
        self.browser
            .fulfill_request(self.id, &Value::Object(m).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_json_regex_pause() {
        let json = Hook::pause(r"oid=\d+").regex().to_json();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["url"], r"oid=\d+");
        assert_eq!(v["match"], "regex");
        assert_eq!(v["action"], "pause");
        assert!(v.get("resource").is_none());
    }

    #[test]
    fn hook_json_fulfill() {
        let json = Hook::new("*hook.test*")
            .fulfill(201, r#"{"ok":true}"#)
            .header("content-type", "application/json")
            .to_json();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["action"], "fulfill");
        assert_eq!(v["status"], 201);
        assert_eq!(v["headers"]["content-type"], "application/json");
        assert_eq!(v["body"], r#"{"ok":true}"#);
    }

    #[test]
    fn modify_json() {
        let json = Modify::new()
            .add_header("X-Lp-Hook", "1")
            .url("https://hook.test/rewritten")
            .to_json();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["setUrl"], "https://hook.test/rewritten");
        assert_eq!(v["addHeaders"]["X-Lp-Hook"], "1");
    }
}
