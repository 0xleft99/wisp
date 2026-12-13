use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure: Option<bool>,
    #[serde(default, rename = "httpOnly", skip_serializing_if = "Option::is_none")]
    pub http_only: Option<bool>,
    #[serde(default, rename = "sameSite", skip_serializing_if = "Option::is_none")]
    pub same_site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Cookie {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            ..Self::default()
        }
    }

    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = Some(secure);
        self
    }

    pub fn http_only(mut self, http_only: bool) -> Self {
        self.http_only = Some(http_only);
        self
    }

    pub fn same_site(mut self, same_site: impl Into<String>) -> Self {
        self.same_site = Some(same_site.into());
        self
    }

    pub fn expires(mut self, expires: f64) -> Self {
        self.expires = Some(expires);
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// `sid=1; token=abc` (Cookie / document.cookie header). Skips attributes
    /// like `Path` / `Secure`. Set `domain` afterwards or use `for_site`.
    pub fn parse_header(header: &str) -> Vec<Self> {
        let mut out = Vec::new();
        for part in header.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() || is_cookie_attr(name) {
                continue;
            }
            out.push(Self::new(name, value.trim()));
        }
        out
    }

    /// Netscape cookie.txt (`domain FLAG path secure expires name value`).
    pub fn parse_netscape(text: &str) -> Vec<Self> {
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 7 {
                continue;
            }
            let mut c = Self::new(cols[5], cols[6])
                .domain(cols[0].trim_start_matches('.'))
                .path(cols[2]);
            if cols[3].eq_ignore_ascii_case("TRUE") {
                c.secure = Some(true);
            }
            if let Ok(exp) = cols[4].parse::<f64>() {
                if exp > 0.0 {
                    c.expires = Some(exp);
                }
            }
            out.push(c);
        }
        out
    }

    /// JSON object / array, Netscape file, or `name=value; …` header.
    ///
    /// Object map values may be a string, a number, or nested JSON:
    /// `{ "uid": 3512345678, "SESSDATA": "…", "extra": {"vip":1} }`.
    pub fn parse(text: &str) -> Result<Vec<Self>, String> {
        let t = text.trim();
        if t.is_empty() {
            return Ok(Vec::new());
        }
        if t.starts_with('[') || t.starts_with('{') {
            let v: serde_json::Value =
                serde_json::from_str(t).map_err(|err| format!("cookies json: {err}"))?;
            return Self::from_json(&v);
        }
        if t.contains('\t') {
            return Ok(Self::parse_netscape(t));
        }
        Ok(Self::parse_header(t))
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        match value {
            serde_json::Value::String(s) => Self::parse(s),
            serde_json::Value::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(cookie_item(item)?);
                }
                Ok(out)
            }
            serde_json::Value::Object(map) => {
                if let Some(cookies) = map.get("cookies") {
                    return Self::from_json(cookies);
                }
                if map.contains_key("name") && map.contains_key("value") {
                    return Ok(vec![cookie_item(value)?]);
                }
                let domain = map.get("domain").and_then(|v| v.as_str());
                let url = map.get("url").and_then(|v| v.as_str());
                let mut out = Vec::new();
                for (name, raw) in map {
                    if matches!(name.as_str(), "domain" | "url" | "path" | "secure") {
                        continue;
                    }
                    let mut c = Self::new(name, json_cookie_value(raw));
                    if let Some(d) = domain {
                        c = c.for_site(d);
                    }
                    if let Some(u) = url {
                        c = c.url(u);
                    }
                    out.push(c);
                }
                Ok(out)
            }
            other => Err(format!(
                "cookies json: expected object or array, got {other}"
            )),
        }
    }

    pub fn for_site(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        if self.path.is_none() {
            self.path = Some("/".into());
        }
        self
    }
}

/// `cookie_domain` belongs to `site` (exact host or either side is a subdomain).
pub fn domain_covers(site: &str, cookie_domain: &str) -> bool {
    fn host(raw: &str) -> std::borrow::Cow<'_, str> {
        let t = raw.trim().trim_start_matches('.');
        if t.bytes().any(|b| b.is_ascii_uppercase()) {
            std::borrow::Cow::Owned(t.to_ascii_lowercase())
        } else {
            std::borrow::Cow::Borrowed(t)
        }
    }
    let site = host(site);
    let domain = host(cookie_domain);
    if site.is_empty() || domain.is_empty() {
        return false;
    }
    if site == domain {
        return true;
    }
    let site_sub = site.len() < domain.len()
        && domain.as_bytes().get(domain.len() - site.len() - 1) == Some(&b'.')
        && domain.ends_with(site.as_ref());
    let parent = domain.len() < site.len()
        && site.as_bytes().get(site.len() - domain.len() - 1) == Some(&b'.')
        && site.ends_with(domain.as_ref());
    site_sub || parent
}

/// `json!({...})`, header string, or `Vec<Cookie>`.
pub trait CookieInput {
    fn to_cookies(self) -> Result<Vec<Cookie>, String>;
}

impl CookieInput for Vec<Cookie> {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Ok(self)
    }
}

impl CookieInput for &[Cookie] {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Ok(self.to_vec())
    }
}

impl CookieInput for serde_json::Value {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Cookie::from_json(&self)
    }
}

impl CookieInput for &serde_json::Value {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Cookie::from_json(self)
    }
}

impl CookieInput for &str {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Cookie::parse(self)
    }
}

impl CookieInput for String {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Cookie::parse(&self)
    }
}

impl CookieInput for &String {
    fn to_cookies(self) -> Result<Vec<Cookie>, String> {
        Cookie::parse(self)
    }
}

fn json_cookie_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn cookie_item(v: &serde_json::Value) -> Result<Cookie, String> {
    let serde_json::Value::Object(map) = v else {
        return Err("cookie item must be an object".into());
    };
    let name = map
        .get("name")
        .and_then(|x| x.as_str())
        .ok_or("cookie missing name")?;
    let value = map.get("value").map(json_cookie_value).unwrap_or_default();
    let mut c = Cookie::new(name, value);
    if let Some(d) = map.get("domain").and_then(|x| x.as_str()) {
        c.domain = Some(d.into());
    }
    if let Some(p) = map.get("path").and_then(|x| x.as_str()) {
        c.path = Some(p.into());
    }
    if let Some(u) = map.get("url").and_then(|x| x.as_str()) {
        c.url = Some(u.into());
    }
    if let Some(s) = map
        .get("sameSite")
        .or_else(|| map.get("same_site"))
        .and_then(|x| x.as_str())
    {
        c.same_site = Some(s.into());
    }
    c.secure = map.get("secure").and_then(|x| x.as_bool());
    c.http_only = map
        .get("httpOnly")
        .or_else(|| map.get("http_only"))
        .and_then(|x| x.as_bool());
    c.expires = map
        .get("expires")
        .or_else(|| map.get("expirationDate"))
        .and_then(|x| x.as_f64());
    Ok(c)
}

fn is_cookie_attr(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "domain"
            | "path"
            | "expires"
            | "max-age"
            | "secure"
            | "httponly"
            | "samesite"
            | "partitioned"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_json() {
        let c = Cookie::new("sid", "1").domain("example.com").path("/");
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"name\":\"sid\""));
        assert!(json.contains("\"domain\":\"example.com\""));
        let back: Cookie = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "sid");
        assert_eq!(back.value, "1");
    }

    #[test]
    fn parse_header_skips_attrs() {
        let list = Cookie::parse_header("sid=1; token=ab; Path=/; Secure; Domain=x.com");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "sid");
        assert_eq!(list[1].value, "ab");
    }

    #[test]
    fn parse_netscape_line() {
        let list =
            Cookie::parse_netscape("# Netscape\n.example.com\tTRUE\t/\tFALSE\t0\tsid\tabc\n");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "sid");
        assert_eq!(list[0].value, "abc");
        assert_eq!(list[0].domain.as_deref(), Some("example.com"));
    }

    #[test]
    fn parse_object_numbers_and_nested_json() {
        let list = Cookie::parse(
            r#"{"domain":"bilibili.com","DedeUserID":3512345678901,"SESSDATA":"xx","extra":{"vip":1}}"#,
        )
        .unwrap();
        assert_eq!(list.len(), 3);
        let uid = list.iter().find(|c| c.name == "DedeUserID").unwrap();
        assert_eq!(uid.value, "3512345678901");
        assert_eq!(uid.domain.as_deref(), Some("bilibili.com"));
        let extra = list.iter().find(|c| c.name == "extra").unwrap();
        assert!(extra.value.contains("\"vip\":1"));
    }

    #[test]
    fn from_json_playwright_and_array() {
        let v = serde_json::json!({
            "cookies": [
                {"name":"sid","value":1,"domain":".x.com","expirationDate":1.0}
            ]
        });
        let list = Cookie::from_json(&v).unwrap();
        assert_eq!(list[0].value, "1");
        assert_eq!(list[0].expires, Some(1.0));
    }

    #[test]
    fn domain_covers_site_and_parent() {
        assert!(super::domain_covers(".douyin.com", "www.douyin.com"));
        assert!(super::domain_covers("www.douyin.com", ".douyin.com"));
        assert!(super::domain_covers("douyin.com", "douyin.com"));
        assert!(!super::domain_covers(".douyin.com", "example.com"));
        assert!(!super::domain_covers(".douyin.com", "notdouyin.com"));
        assert!(!super::domain_covers("", "a.com"));
    }
}
