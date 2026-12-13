//! Typed page reads. Matching JS stays here so app code gets IDE completion.

use crate::{locate::By, Browser, Elem, Error, ErrorKind, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Captcha {
    None,
    Aliyun,
    Geetest,
}

#[derive(Clone, Debug)]
pub struct PageView {
    pub url: String,
    pub title: String,
    pub text: String,
    pub phone: Option<Elem>,
    pub password: Option<Elem>,
    pub sms: Option<Elem>,
    pub captcha: Captcha,
    pub alerts: Vec<String>,
}

impl PageView {
    pub fn has_phone(&self) -> bool {
        self.phone.is_some()
    }

    pub fn has_captcha(&self) -> bool {
        self.captcha != Captcha::None
    }

    pub fn looks_logged_in(&self) -> bool {
        let href = self.url.as_str();
        if href.contains("/login") {
            return false;
        }
        let text = self.text.as_str();
        text.contains("退出") || text.contains("个人中心") || text.contains("Logout")
    }
}

const ALERT_HOOK: &str = r#"(function(){
  if(window.__lpAlertReady)return 'ok';
  window.__lpAlertReady=true;
  window.__lpAlerts=[];
  var a=window.alert;
  window.alert=function(m){window.__lpAlerts.push(String(m));if(a)a(m)};
  return 'ok';
})()"#;

/// Why a page fault was recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageFaultKind {
    /// `window` `error` event.
    Error,
    /// `unhandledrejection`.
    Rejection,
    /// A `crypto.subtle` call rejected.
    Crypto,
    /// `XMLHttpRequest` finished with status >= 400.
    Http,
}

impl std::fmt::Display for PageFaultKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Rejection => "reject",
            Self::Crypto => "crypto",
            Self::Http => "xhr",
        })
    }
}

/// One captured page fault. `message` is already clipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageFault {
    pub kind: PageFaultKind,
    pub message: String,
}

const FAULT_HOOK: &str = r#"(function(){
  if (window.__lpFaultReady) return "ok";
  window.__lpFaultReady = true;
  window.__lpFaults = [];
  function push(kind, msg) {
    if (window.__lpFaults.length < 20) {
      window.__lpFaults.push({ kind: kind, message: String(msg).slice(0, 700) });
    }
  }
  window.addEventListener("error", function(e) {
    var src = String(e.filename || "").split("/").pop();
    push("error", String(e.message || "error") + " @" + src + ":" + (e.lineno || 0));
  });
  window.addEventListener("unhandledrejection", function(e) {
    var r = e.reason;
    var msg = r && (r.stack || r.message) ? String(r.stack || r.message) : String(r);
    push("reject", msg);
  });
  var subtle = crypto && crypto.subtle;
  if (subtle) {
    ["digest","importKey","exportKey","encrypt","decrypt","sign","verify","deriveBits","generateKey"].forEach(function(name) {
      var orig = subtle[name];
      if (typeof orig !== "function") return;
      subtle[name] = function() {
        var alg = arguments[0];
        var label = name + " " + (alg && alg.name ? alg.name : typeof alg === "string" ? alg : "");
        var p = orig.apply(this, arguments);
        if (p && typeof p.then === "function") {
          p.then(null, function(err) {
            push("crypto", label + " " + (err && err.name) + " " + (err && err.message));
          });
        }
        return p;
      };
    });
  }
  var open = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(method, url) {
    this.__lpUrl = String(url || "").split("?")[0].slice(0, 120);
    return open.apply(this, arguments);
  };
  var send = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function() {
    this.addEventListener("loadend", function() {
      if (this.status >= 400) push("xhr", this.status + " " + (this.__lpUrl || ""));
    });
    return send.apply(this, arguments);
  };
  return "ok";
})()"#;

impl Browser {
    /// Capture `window.alert` into `page.alerts()`. Inject before `goto`.
    pub fn capture_alerts(&mut self) -> Result<()> {
        self.add_inject_script(ALERT_HOOK)?;
        let _ = self.eval(ALERT_HOOK);
        Ok(())
    }

    pub fn alerts(&mut self) -> Result<Vec<String>> {
        match self.eval_value("window.__lpAlerts||[]")? {
            serde_json::Value::Array(items) => Ok(items
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()),
            other => Ok(vec![other.to_string()]),
        }
    }

    /// Record page errors, unhandled rejections, WebCrypto failures, and XHR
    /// statuses >= 400. Call before `open` / `play`.
    pub fn capture_page_faults(&mut self) -> Result<()> {
        self.add_inject_script(FAULT_HOOK)?;
        let _ = self.eval(FAULT_HOOK);
        Ok(())
    }

    pub fn page_faults(&mut self) -> Result<Vec<PageFault>> {
        let v = self.eval_value("window.__lpFaults||[]")?;
        let Some(items) = v.as_array() else {
            return Ok(Vec::new());
        };
        let mut faults = Vec::with_capacity(items.len());
        for item in items {
            let Some(kind) = item
                .get("kind")
                .and_then(|k| k.as_str())
                .and_then(parse_fault_kind)
            else {
                continue;
            };
            let message = item
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("")
                .to_string();
            faults.push(PageFault { kind, message });
        }
        Ok(faults)
    }

    pub fn body_text(&mut self) -> Result<String> {
        match self.eval_value(
            "(document.body&&document.body.innerText||'').replace(/\\s+/g,' ').trim()",
        )? {
            serde_json::Value::String(s) => Ok(s),
            other => Ok(other.to_string()),
        }
    }

    /// `<input>` / `<textarea>` value. Empty string when the control exists but is blank.
    pub fn value(&mut self, selector: &str) -> Result<String> {
        let sel = serde_json::to_string(selector).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: err.to_string(),
        })?;
        match self.eval_value(&format!(
            "(function(){{var e=document.querySelector({sel});return e==null?null:String(e.value==null?'':e.value);}})()"
        ))? {
            serde_json::Value::String(s) => Ok(s),
            serde_json::Value::Null => Err(Error {
                kind: ErrorKind::NotFound,
                message: format!("selector not found: {selector}"),
            }),
            other => Ok(other.to_string()),
        }
    }

    pub fn exists(&mut self, q: impl Into<By>) -> bool {
        let by = q.into();
        match &by {
            By::Css(sel) => css_exists(self, sel),
            _ => self.ele(by).is_ok(),
        }
    }

    pub fn try_click(&mut self, q: impl Into<By>) -> Result<bool> {
        let by = q.into();
        if !self.exists(by.clone()) {
            return Ok(false);
        }
        let sel = self.resolve(by)?;
        self.click(&sel)?;
        Ok(true)
    }

    pub fn click_on(&mut self, q: impl Into<By>) -> Result<()> {
        let sel = self.resolve(q)?;
        self.click(&sel)
    }

    pub fn fill_on(&mut self, q: impl Into<By>, text: &str) -> Result<()> {
        let sel = self.resolve(q)?;
        self.fill(&sel, text)
    }

    pub fn wait_on(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let by = q.into();
        if let By::Css(sel) = &by {
            return self.wait_selector(sel, timeout_ms);
        }
        let sel = self.resolve(by)?;
        self.wait_selector(&sel, timeout_ms)
    }

    pub fn click_text(&mut self, text: &str) -> Result<()> {
        self.click_on(By::text(text))
    }

    /// Click the first visible button/link whose text matches, in order.
    pub fn click_texts(
        &mut self,
        texts: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<String> {
        self.click_any(texts.into_iter().map(|t| By::text(t.as_ref())))
    }

    pub fn click_any(&mut self, qs: impl IntoIterator<Item = impl Into<By>>) -> Result<String> {
        for q in qs {
            let by = q.into();
            if self.try_click(by.clone())? {
                return Ok(format!("{by:?}"));
            }
        }
        Err(Error {
            kind: ErrorKind::NotFound,
            message: "click_any: none matched".into(),
        })
    }

    pub fn fill_any(
        &mut self,
        qs: impl IntoIterator<Item = impl Into<By>>,
        text: &str,
    ) -> Result<String> {
        for q in qs {
            let by = q.into();
            if !self.exists(by.clone()) {
                continue;
            }
            if let Ok(sel) = self.resolve(by) {
                if self.fill(&sel, text).is_ok() {
                    return Ok(sel);
                }
            }
        }
        Err(Error {
            kind: ErrorKind::NotFound,
            message: "fill_any: none matched".into(),
        })
    }

    pub fn fill_phone(&mut self, phone: &str) -> Result<String> {
        self.fill_any(
            [
                By::phone(),
                By::css("input[autocomplete=tel]"),
                By::css("input[type=tel]"),
                By::placeholder("手机"),
            ],
            phone,
        )
    }

    pub fn fill_password(&mut self, password: &str) -> Result<String> {
        self.fill_any([By::password(), By::css("input[type=password]")], password)
    }

    pub fn fill_sms(&mut self, code: &str) -> Result<String> {
        self.fill_any(
            [
                By::sms_code(),
                By::placeholder("验证码"),
                By::css("input[name*=code]"),
                By::css("input[maxlength='4']"),
                By::css("input[maxlength='6']"),
            ],
            code,
        )
    }

    pub fn slide_any(
        &mut self,
        knobs: impl IntoIterator<Item = impl Into<By>>,
        distances: &[f64],
    ) -> Result<bool> {
        for q in knobs {
            let by = q.into();
            if !self.exists(by.clone()) {
                continue;
            }
            let Ok(sel) = self.resolve(by) else {
                continue;
            };
            for dx in distances {
                let _ = self.slide(&sel, *dx);
                self.pump(400)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub fn detect_captcha(&mut self) -> Result<Captcha> {
        // A hidden widget is still in the DOM (企查查 keeps a Geetest box at
        // display:none). Only a box the user can see is a captcha.
        if css_visible(self, "#aliyunCaptcha-window-popup")
            || css_visible(self, ".aliyun-captcha")
            || css_visible(self, "iframe[src*='captcha']")
        {
            return Ok(Captcha::Aliyun);
        }
        if css_visible(self, ".geetest_holder") || css_visible(self, ".geetest_box") {
            return Ok(Captcha::Geetest);
        }
        Ok(Captcha::None)
    }

    pub fn view(&mut self) -> Result<PageView> {
        Ok(PageView {
            url: self.url().unwrap_or_default(),
            title: self.title().unwrap_or_default(),
            text: self.body_text().unwrap_or_default(),
            phone: self.ele(By::phone()).ok(),
            password: self.ele(By::password()).ok(),
            sms: self.ele(By::sms_code()).ok(),
            captcha: self.detect_captcha()?,
            alerts: self.alerts().unwrap_or_default(),
        })
    }

    pub fn recent_hits(
        &mut self,
        needles: impl IntoIterator<Item = impl AsRef<str>>,
        n: usize,
    ) -> Result<Vec<crate::HttpRecord>> {
        let needles: Vec<String> = needles
            .into_iter()
            .map(|s| s.as_ref().to_string())
            .collect();
        let list = self.list_requests()?;
        Ok(list
            .into_iter()
            .rev()
            .filter(|r| needles.iter().any(|k| r.url.contains(k)))
            .take(n)
            .collect())
    }
}

fn parse_fault_kind(kind: &str) -> Option<PageFaultKind> {
    match kind {
        "error" => Some(PageFaultKind::Error),
        "reject" => Some(PageFaultKind::Rejection),
        "crypto" => Some(PageFaultKind::Crypto),
        "xhr" => Some(PageFaultKind::Http),
        _ => None,
    }
}

fn css_exists(page: &mut Browser, sel: &str) -> bool {
    let Ok(s) = serde_json::to_string(sel) else {
        return false;
    };
    matches!(
        page.eval_value(&format!("!!document.querySelector({s})")),
        Ok(serde_json::Value::Bool(true))
    )
}

fn css_visible(page: &mut Browser, sel: &str) -> bool {
    let Ok(s) = serde_json::to_string(sel) else {
        return false;
    };
    matches!(
        page.eval_value(&format!(
            "(function(){{var el=document.querySelector({s});if(!el||!el.getBoundingClientRect)return false;if(el.checkVisibility&&!el.checkVisibility())return false;var r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)return false;function hid(st){{return !!st&&(st.display==='none'||st.visibility==='hidden');}}if(hid(getComputedStyle(el)))return false;var p=el.parentElement;while(p){{if(hid(getComputedStyle(p)))return false;p=p.parentElement;}}return true;}})()"
        )),
        Ok(serde_json::Value::Bool(true))
    )
}
