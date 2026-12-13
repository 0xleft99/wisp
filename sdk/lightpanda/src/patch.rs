//! Typed page environment. Chain like [`Fingerprint`]; the crate emits the JS.
//! Set `href` / `origin` / `referrer` to the site you are talking to — no
//! `function () { navigator.xx = 1 }`.
//!
//! [`Patch::site`] only spoofs JS `location` / `document.URL`. Cookie writes
//! and XHR still use the engine-committed URL (`Browser::url`). Call
//! [`Browser::ensure_origin`] (live page) or [`Browser::ensure_origin_html`]
//! (stub / already-fetched body) before `document.cookie` or same-origin XHR.

use crate::{Browser, BrowserBuilder, Result};

/// Location + document fields for 补环境. Unset fields are omitted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    href: Option<String>,
    origin: Option<String>,
    protocol: Option<String>,
    host: Option<String>,
    hostname: Option<String>,
    port: Option<String>,
    pathname: Option<String>,
    search: Option<String>,
    hash: Option<String>,
    referrer: Option<String>,
    domain: Option<String>,
    title: Option<String>,
    name: Option<String>,
    stealth: bool,
    script: Option<String>,
}

impl Patch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fill JS `href` / `origin` / `host` / `pathname` / … from one site URL.
    /// Does not navigate and does not change the cookie / XHR origin.
    pub fn site(url: impl AsRef<str>) -> Self {
        let parts = parse_site(url.as_ref());
        Self {
            href: Some(parts.href),
            origin: Some(parts.origin),
            protocol: Some(parts.protocol),
            host: Some(parts.host),
            hostname: Some(parts.hostname.clone()),
            port: Some(parts.port),
            pathname: Some(parts.pathname),
            search: Some(parts.search),
            hash: Some(parts.hash),
            domain: Some(parts.hostname),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn href(mut self, v: impl Into<String>) -> Self {
        self.href = Some(v.into());
        self
    }

    #[must_use]
    pub fn origin(mut self, v: impl Into<String>) -> Self {
        self.origin = Some(v.into());
        self
    }

    #[must_use]
    pub fn protocol(mut self, v: impl Into<String>) -> Self {
        self.protocol = Some(v.into());
        self
    }

    #[must_use]
    pub fn host(mut self, v: impl Into<String>) -> Self {
        self.host = Some(v.into());
        self
    }

    #[must_use]
    pub fn hostname(mut self, v: impl Into<String>) -> Self {
        self.hostname = Some(v.into());
        self
    }

    #[must_use]
    pub fn port(mut self, v: impl Into<String>) -> Self {
        self.port = Some(v.into());
        self
    }

    #[must_use]
    pub fn pathname(mut self, v: impl Into<String>) -> Self {
        self.pathname = Some(v.into());
        self
    }

    #[must_use]
    pub fn search(mut self, v: impl Into<String>) -> Self {
        self.search = Some(v.into());
        self
    }

    #[must_use]
    pub fn hash(mut self, v: impl Into<String>) -> Self {
        self.hash = Some(v.into());
        self
    }

    #[must_use]
    pub fn referrer(mut self, v: impl Into<String>) -> Self {
        self.referrer = Some(v.into());
        self
    }

    #[must_use]
    pub fn domain(mut self, v: impl Into<String>) -> Self {
        self.domain = Some(v.into());
        self
    }

    #[must_use]
    pub fn title(mut self, v: impl Into<String>) -> Self {
        self.title = Some(v.into());
        self
    }

    #[must_use]
    pub fn name(mut self, v: impl Into<String>) -> Self {
        self.name = Some(v.into());
        self
    }

    /// `navigator.webdriver` + `window.chrome.runtime`. Fingerprint still owns UA.
    #[must_use]
    pub fn stealth(mut self) -> Self {
        self.stealth = true;
        self
    }

    /// Escape hatch. Prefer [`site`] / [`href`].
    pub fn script(src: impl Into<String>) -> Self {
        Self {
            script: Some(src.into()),
            ..Self::default()
        }
    }

    pub fn to_script(&self) -> String {
        if let Some(raw) = &self.script {
            if self.href.is_none() && !self.stealth {
                return raw.clone();
            }
        }
        let mut js = String::from("(function(){\n");
        if self.stealth {
            js.push_str(
                "try{Object.defineProperty(navigator,'webdriver',{get:function(){return undefined},configurable:true});}catch(e){}\n\
                 if(!window.chrome)window.chrome={};\n\
                 if(!window.chrome.runtime)window.chrome.runtime={};\n",
            );
        }
        let loc = [
            ("href", self.href.as_deref()),
            ("origin", self.origin.as_deref()),
            ("protocol", self.protocol.as_deref()),
            ("host", self.host.as_deref()),
            ("hostname", self.hostname.as_deref()),
            ("port", self.port.as_deref()),
            ("pathname", self.pathname.as_deref()),
            ("search", self.search.as_deref()),
            ("hash", self.hash.as_deref()),
        ];
        if loc.iter().any(|(_, v)| v.is_some()) {
            js.push_str("var L={};\n");
            for (key, val) in loc {
                if let Some(val) = val {
                    if val.is_empty() {
                        continue;
                    }
                    js.push_str("L.");
                    js.push_str(key);
                    js.push('=');
                    js.push_str(&js_str(val));
                    js.push_str(";\n");
                }
            }
            js.push_str(
                "function P(o,k,g){try{Object.defineProperty(o,k,{get:g,configurable:true});}catch(e){}}\n\
                 if(L.href){P(location,'href',function(){return L.href});P(document,'URL',function(){return L.href});P(document,'documentURI',function(){return L.href});P(document,'baseURI',function(){return L.href});}\n\
                 if(L.origin){P(location,'origin',function(){return L.origin});P(window,'origin',function(){return L.origin});}\n\
                 if(L.protocol)P(location,'protocol',function(){return L.protocol});\n\
                 if(L.host)P(location,'host',function(){return L.host});\n\
                 if(L.hostname)P(location,'hostname',function(){return L.hostname});\n\
                 if(L.port)P(location,'port',function(){return L.port});\n\
                 if(L.pathname)P(location,'pathname',function(){return L.pathname});\n\
                 if(L.search)P(location,'search',function(){return L.search});\n\
                 if(L.hash)P(location,'hash',function(){return L.hash});\n",
            );
        }
        if let Some(v) = &self.referrer {
            js.push_str(&format!(
                "try{{Object.defineProperty(document,'referrer',{{get:function(){{return {}}},configurable:true}});}}catch(e){{}}\n",
                js_str(v)
            ));
        }
        if let Some(v) = &self.domain {
            js.push_str(&format!(
                "try{{Object.defineProperty(document,'domain',{{get:function(){{return {}}},configurable:true}});}}catch(e){{}}\n",
                js_str(v)
            ));
        }
        if let Some(v) = &self.title {
            js.push_str(&format!(
                "try{{document.title={};}}catch(e){{}}\n",
                js_str(v)
            ));
        }
        if let Some(v) = &self.name {
            js.push_str(&format!("try{{window.name={};}}catch(e){{}}\n", js_str(v)));
        }
        if let Some(raw) = &self.script {
            js.push_str(raw);
            js.push('\n');
        }
        js.push_str("})();");
        js
    }

    pub fn apply(&self, page: &mut Browser) -> Result<()> {
        page.add_inject_script(&self.to_script())
    }

    pub fn eval(&self, page: &mut Browser) -> Result<String> {
        page.eval(&self.to_script())
    }
}

impl Browser {
    /// Queue the env for later navigations. If a document exists, run it now.
    /// Does not change [`Browser::url`] — cookie / XHR still follow that.
    pub fn patch(&mut self, p: impl Into<Patch>) -> Result<()> {
        let p = p.into();
        p.apply(self)?;
        if self.page_count() > 0 {
            let _ = p.eval(self);
        }
        Ok(())
    }

    pub fn set_env(&mut self, p: impl Into<Patch>) -> Result<()> {
        self.patch(p)
    }
}

impl BrowserBuilder {
    pub fn patch(self, p: impl Into<Patch>) -> Self {
        self.inject(p.into().to_script())
    }
}

struct SiteParts {
    href: String,
    origin: String,
    protocol: String,
    host: String,
    hostname: String,
    port: String,
    pathname: String,
    search: String,
    hash: String,
}

/// Engine-committed URL is not a real http(s) document (`about:blank`,
/// `data:`, empty). `location.href` after [`Patch::site`] can still lie.
pub fn is_blank_url(url: &str) -> bool {
    let url = url.trim();
    url.is_empty()
        || url.eq_ignore_ascii_case("null")
        || url.eq_ignore_ascii_case("about:blank")
        || url.eq_ignore_ascii_case("about:srcdoc")
        || url.to_ascii_lowercase().starts_with("about:")
        || url.to_ascii_lowercase().starts_with("data:")
}

/// Engine-committed URL is http(s) and shares host with `site`.
pub fn origin_matches(url: &str, site: &str) -> bool {
    if is_blank_url(url) {
        return false;
    }
    let page = parse_site(url);
    let want = parse_site(site);
    if page.protocol != "http:" && page.protocol != "https:" {
        return false;
    }
    if page.hostname.is_empty() || want.hostname.is_empty() {
        return false;
    }
    page.hostname.eq_ignore_ascii_case(&want.hostname)
}

fn parse_site(raw: &str) -> SiteParts {
    let href = raw.to_string();
    let (scheme, after) = match raw.find("://") {
        Some(i) => (&raw[..i], &raw[i + 3..]),
        None => ("https", raw.trim_start_matches('/')),
    };
    let protocol = format!("{scheme}:");
    let after = match after.find('@') {
        Some(i) => &after[i + 1..],
        None => after,
    };
    let slash = after.find('/');
    let q = after.find('?');
    let h = after.find('#');
    let host_end = [slash, q, h]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(after.len());
    let hostport = &after[..host_end];
    let rest = &after[host_end..];
    let (hostname, port) = match hostport.rsplit_once(':') {
        Some((n, p)) if !n.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (n, p),
        _ => (hostport, ""),
    };
    let hash = if let Some(i) = rest.find('#') {
        rest[i..].to_string()
    } else {
        String::new()
    };
    let no_hash = rest.split('#').next().unwrap_or("");
    let (pathname, search) = match no_hash.find('?') {
        Some(i) => (no_hash[..i].to_string(), no_hash[i..].to_string()),
        None => (no_hash.to_string(), String::new()),
    };
    let pathname = if pathname.is_empty() {
        "/".into()
    } else {
        pathname
    };
    let host = if port.is_empty() {
        hostname.to_string()
    } else {
        format!("{hostname}:{port}")
    };
    let origin = format!("{protocol}//{hostname}");
    SiteParts {
        href,
        origin,
        protocol,
        host,
        hostname: hostname.to_string(),
        port: port.to_string(),
        pathname,
        search,
        hash,
    }
}

fn js_str(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_fills_location() {
        let p = Patch::site("https://www.example.com/login?from=1#x");
        assert_eq!(
            p.href.as_deref(),
            Some("https://www.example.com/login?from=1#x")
        );
        assert_eq!(p.origin.as_deref(), Some("https://www.example.com"));
        assert_eq!(p.protocol.as_deref(), Some("https:"));
        assert_eq!(p.host.as_deref(), Some("www.example.com"));
        assert_eq!(p.pathname.as_deref(), Some("/login"));
        assert_eq!(p.search.as_deref(), Some("?from=1"));
        assert_eq!(p.hash.as_deref(), Some("#x"));
        let js = p
            .referrer("https://www.example.com/")
            .title("登录")
            .to_script();
        assert!(js.contains("www.example.com/login"));
        assert!(js.contains("document"));
        assert!(js.contains("},configurable:true"), "{js}");
        assert!(!js.contains("};configurable"), "{js}");
        assert!(js.contains("\\u") || js.contains("登录") || js.contains("title"));
    }

    #[test]
    fn stealth_chain() {
        let js = Patch::site("https://example.com/").stealth().to_script();
        assert!(!js.contains("=;"), "{js}");
        assert!(js.contains("webdriver"));
        assert!(js.contains("example.com"));
    }

    #[test]
    fn blank_vs_real_origin() {
        assert!(is_blank_url(""));
        assert!(is_blank_url("about:blank"));
        assert!(is_blank_url("ABOUT:BLANK"));
        assert!(is_blank_url("data:text/html,hi"));
        assert!(!is_blank_url("https://www.example.com/path"));
        assert!(origin_matches(
            "https://www.example.com/path",
            "https://www.example.com/"
        ));
        assert!(!origin_matches("about:blank", "https://www.example.com/"));
        assert!(!origin_matches(
            "https://other.test/",
            "https://www.example.com/"
        ));
    }
}
