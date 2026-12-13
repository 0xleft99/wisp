//! A call into a function the page already defined.
//!
//! The function stays in the page. This module only types the call: options are
//! a `Serialize` struct (the editor completes its fields), callbacks and the
//! follow-up method are identifiers, and a URL watch stores the exchange on
//! the page. [`Call::script`] is what the engine runs.

use serde_json::Value;

use crate::protocol::{js_path, one_ident};
use crate::{Error, ErrorKind, Result};

/// Where a page callback's argument is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Capture {
    /// `String(argument)`.
    Text(String),
    /// Object field when present, otherwise the argument itself, as a string.
    Field { slot: String, field: String },
}

impl Capture {
    pub fn text(slot: impl Into<String>) -> Self {
        Self::Text(slot.into())
    }

    pub fn field(slot: impl Into<String>, field: impl Into<String>) -> Self {
        Self::Field {
            slot: slot.into(),
            field: field.into(),
        }
    }

    fn slot(&self) -> &str {
        match self {
            Self::Text(slot) | Self::Field { slot, .. } => slot,
        }
    }
}

/// Remember `XMLHttpRequest` bodies whose URL contains one of `urls`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XhrWatch {
    urls: Vec<String>,
    request: String,
    response: String,
}

impl XhrWatch {
    pub fn urls<I, S>(urls: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            urls: urls.into_iter().map(Into::into).collect(),
            request: "request".into(),
            response: "response".into(),
        }
    }

    pub fn request(mut self, slot: impl Into<String>) -> Self {
        self.request = slot.into();
        self
    }

    pub fn response(mut self, slot: impl Into<String>) -> Self {
        self.response = slot.into();
        self
    }
}

#[derive(Clone, Debug)]
struct Hook {
    name: String,
    capture: Capture,
}

/// Typed call. Build it, then [`crate::Browser::install`].
#[derive(Clone, Debug)]
pub struct Call {
    path: String,
    mount: Option<String>,
    options: Value,
    options_err: Option<String>,
    hooks: Vec<Hook>,
    method: Option<String>,
    constructor: bool,
    watch: Option<XhrWatch>,
}

impl Call {
    /// `path` is a dotted chain on `window`, such as `"Widget.create"`.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            mount: None,
            options: Value::Object(serde_json::Map::new()),
            options_err: None,
            hooks: Vec::new(),
            method: None,
            constructor: false,
            watch: None,
        }
    }

    /// First argument is `document.querySelector(selector)`.
    pub fn mount(mut self, selector: impl Into<String>) -> Self {
        self.mount = Some(selector.into());
        self
    }

    /// Second argument (or the only argument, when there is no mount).
    /// Field names complete on `value`'s type.
    pub fn options(mut self, value: &impl serde::Serialize) -> Self {
        match serde_json::to_value(value) {
            Ok(value) => {
                self.options = value;
                self.options_err = None;
            }
            Err(err) => self.options_err = Some(err.to_string()),
        }
        self
    }

    /// Use `new` instead of a plain call.
    pub fn constructor(mut self) -> Self {
        self.constructor = true;
        self
    }

    /// Merge `name` into the options object. The callback stores its argument
    /// in `capture`'s slot ([`crate::Browser::slot`]).
    pub fn on(mut self, name: impl Into<String>, capture: Capture) -> Self {
        self.hooks.push(Hook {
            name: name.into(),
            capture,
        });
        self
    }

    /// Call this method on the returned object, with no arguments.
    pub fn then(mut self, method: impl Into<String>) -> Self {
        self.method = Some(method.into());
        self
    }

    /// Keep the matching request body and response text.
    pub fn watch(mut self, watch: XhrWatch) -> Self {
        self.watch = Some(watch);
        self
    }

    pub fn script(&self) -> Result<String> {
        if let Some(err) = &self.options_err {
            return Err(invalid(format!("call options: {err}")));
        }
        let path = js_path(&self.path)?;
        let mut hooks = String::new();
        for hook in &self.hooks {
            one_ident(&hook.name)?;
            one_ident(hook.capture.slot())?;
            if let Capture::Field { field, .. } = &hook.capture {
                one_ident(field)?;
            }
            hooks.push_str(&hook_js(&hook.name, &hook.capture));
        }
        if let Some(method) = &self.method {
            one_ident(method)?;
        }
        let watch = match &self.watch {
            Some(watch) => Some(watch_js(watch)?),
            None => None,
        };
        let mount = self
            .mount
            .as_ref()
            .map(|selector| serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".into()));
        let options = self.options.to_string();
        let new_kw = if self.constructor { "new " } else { "" };
        let args = match &mount {
            Some(selector) => format!("document.querySelector({selector}),opts"),
            None => "opts".into(),
        };
        let method = match &self.method {
            Some(method) => format!(
                "if(window.__wispCall&&typeof window.__wispCall.{method}===\"function\")window.__wispCall.{method}();"
            ),
            None => String::new(),
        };
        let watch = watch.unwrap_or_default();
        Ok(format!(
            "return (function(){{try{{\
var slot=window.__wispSlot||(window.__wispSlot={{}});\
{watch}\
var opts=Object.assign({{}},{options});\
{hooks}\
window.__wispCall={new_kw}{path}({args});\
{method}\
return true;\
}}catch(e){{return String(e&&e.message||e);}}}})()"
        ))
    }
}

fn hook_js(name: &str, capture: &Capture) -> String {
    let name = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
    match capture {
        Capture::Text(slot) => {
            let slot = serde_json::to_string(slot).unwrap_or_else(|_| "\"\"".into());
            format!(
                "opts[{name}]=function(arg){{window.__wispSlot[{slot}]=arg==null?\"\":String(arg);}};"
            )
        }
        Capture::Field { slot, field } => {
            let slot = serde_json::to_string(slot).unwrap_or_else(|_| "\"\"".into());
            let field = serde_json::to_string(field).unwrap_or_else(|_| "\"\"".into());
            format!(
                "opts[{name}]=function(arg){{var v=arg;if(arg&&typeof arg===\"object\"&&arg[{field}]!=null)v=arg[{field}];window.__wispSlot[{slot}]=v==null?\"\":String(v);}};"
            )
        }
    }
}

fn watch_js(watch: &XhrWatch) -> Result<String> {
    if watch.urls.is_empty() {
        return Err(invalid("xhr watch needs a url fragment"));
    }
    one_ident(&watch.request)?;
    one_ident(&watch.response)?;
    let mut tests = String::new();
    for (i, url) in watch.urls.iter().enumerate() {
        if url.is_empty() {
            return Err(invalid("xhr watch needs a url fragment"));
        }
        if i > 0 {
            tests.push_str("||");
        }
        let url = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".into());
        tests.push_str(&format!("u.indexOf({url})>=0"));
    }
    let request = serde_json::to_string(&watch.request).unwrap_or_else(|_| "\"\"".into());
    let response = serde_json::to_string(&watch.response).unwrap_or_else(|_| "\"\"".into());
    Ok(format!(
        "if(!XMLHttpRequest.prototype.__wispTap){{\
var xo=XMLHttpRequest.prototype.open,xs=XMLHttpRequest.prototype.send;\
XMLHttpRequest.prototype.open=function(m,u){{this.__wispUrl=u;return xo.apply(this,arguments);}};\
XMLHttpRequest.prototype.send=function(body){{\
var self=this;\
this.addEventListener(\"load\",function(){{\
var u=String(self.__wispUrl||\"\");\
if({tests}){{\
window.__wispSlot[{request}]=String(body||\"\");\
window.__wispSlot[{response}]=String(self.responseText||\"\");\
}}\
}});\
return xs.apply(this,arguments);\
}};\
XMLHttpRequest.prototype.__wispTap=true;\
}}"
    ))
}

pub(crate) fn slot_script(name: &str) -> Result<String> {
    one_ident(name)?;
    let name = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
    Ok(format!(
        "return (function(){{var slot=window.__wispSlot;if(!slot)return \"\";var v=slot[{name}];return v==null?\"\":String(v);}})()"
    ))
}

pub(crate) fn clear_slots_script(names: &[&str]) -> Result<String> {
    let mut body = String::from("var slot=window.__wispSlot||(window.__wispSlot={});");
    for name in names {
        one_ident(name)?;
        let name = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
        body.push_str(&format!("slot[{name}]=\"\";"));
    }
    Ok(format!("return (function(){{{body}return true;}})()"))
}

pub(crate) fn invoke_script(method: &str) -> Result<String> {
    let method = one_ident(method)?;
    Ok(format!(
        "return (function(){{var obj=window.__wispCall;if(obj&&typeof obj.{method}===\"function\"){{obj.{method}();return true;}}return false;}})()"
    ))
}

fn invalid(message: impl Into<String>) -> Error {
    Error {
        kind: ErrorKind::Invalid,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Serialize)]
    struct Panel<'a> {
        #[serde(rename = "appId")]
        app_id: &'a str,
        style: &'a str,
    }

    #[test]
    fn call_script_is_typed_fields() {
        let script = Call::new("Widget.create")
            .mount("#panel")
            .options(&Panel {
                app_id: "app",
                style: "popup",
            })
            .on("success", Capture::field("token", "token"))
            .then("show")
            .watch(
                XhrWatch::urls(["/api/v1", "verify"])
                    .request("req")
                    .response("body"),
            )
            .script()
            .unwrap();
        assert!(script.contains("window.Widget.create("));
        assert!(script.contains("document.querySelector(\"#panel\")"));
        assert!(script.contains("\"appId\":\"app\""));
        assert!(script.contains("opts[\"success\"]=function(arg)"));
        assert!(script.contains("window.__wispCall.show()"));
        assert!(script.contains("u.indexOf(\"/api/v1\")>=0"));
        assert!(script.contains("window.__wispSlot[\"body\"]"));
        assert!(!script.contains("__dx"));
    }

    #[test]
    fn call_rejects_a_bad_name() {
        assert!(Call::new("Widget.create()").script().is_err());
        assert!(Call::new("Widget.create").then("show()").script().is_err());
        assert!(Call::new("Widget.create")
            .on("on success", Capture::text("token"))
            .script()
            .is_err());
        assert!(Call::new("Widget.create")
            .watch(XhrWatch::urls(["/api/v1"]).request("re q").response("body"))
            .script()
            .is_err());
        assert!(slot_script("body").unwrap().contains("__wispSlot"));
        assert!(slot_script("a b").is_err());
        assert!(clear_slots_script(&["req", "body"])
            .unwrap()
            .contains("slot[\"req\"]=\"\""));
        assert!(invoke_script("reload").unwrap().contains("obj.reload()"));
        assert!(invoke_script("reload()").is_err());
    }
}
