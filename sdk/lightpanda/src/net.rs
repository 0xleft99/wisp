use std::collections::BTreeMap;

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;

/// Header map that accepts JSON objects or `[[name, value], …]` arrays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderMap {
    pub items: Vec<(String, String)>,
}

impl HeaderMap {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.items
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<'de> Deserialize<'de> for HeaderMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = HeaderMap;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("object or array of [name, value]")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<HeaderMap, A::Error> {
                let mut items = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, String>()? {
                    items.push((k, v));
                }
                Ok(HeaderMap { items })
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<HeaderMap, A::Error> {
                let mut items = Vec::new();
                while let Some(pair) = seq.next_element::<Vec<String>>()? {
                    if pair.len() >= 2 {
                        items.push((pair[0].clone(), pair[1].clone()));
                    } else {
                        return Err(de::Error::custom("header pair needs name and value"));
                    }
                }
                Ok(HeaderMap { items })
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// One row from `requests()` / `request(id)` (xhr/fetch include bodies).
#[derive(Clone, Debug, Deserialize)]
pub struct HttpRecord {
    pub id: u32,
    pub method: String,
    pub url: String,
    #[serde(rename = "type")]
    pub resource: String,
    pub status: i32,
    #[serde(default, rename = "reqHeaders")]
    pub req_headers: HeaderMap,
    #[serde(default, rename = "reqBody", deserialize_with = "de_body")]
    pub req_body: Option<String>,
    #[serde(default, rename = "resHeaders")]
    pub res_headers: HeaderMap,
    #[serde(default, rename = "resBody", deserialize_with = "de_body")]
    pub res_body: Option<String>,
}

/// The engine writes a text body as a string, and sometimes as a byte array.
fn de_body<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(text)) => Some(text),
        Some(serde_json::Value::Array(items)) => {
            let mut bytes = Vec::with_capacity(items.len());
            for item in items {
                let Some(n) = item.as_u64() else {
                    return Ok(None);
                };
                if n > 255 {
                    return Ok(None);
                }
                bytes.push(n as u8);
            }
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        Some(_) => None,
    })
}

impl HttpRecord {
    pub fn is_xhr(&self) -> bool {
        self.resource.eq_ignore_ascii_case("xhr") || self.resource.eq_ignore_ascii_case("fetch")
    }

    pub fn query(&self, key: &str) -> Option<String> {
        query_param(&self.url, key)
    }
}

/// Paused or hook-hit request (request side only).
#[derive(Clone, Debug, Deserialize)]
pub struct PendingRequest {
    pub id: u32,
    #[serde(default, rename = "ruleId")]
    pub rule_id: Option<u32>,
    #[serde(default)]
    pub action: Option<String>,
    pub method: String,
    pub url: String,
    #[serde(rename = "type")]
    pub resource: String,
    #[serde(default)]
    pub headers: HeaderMap,
    #[serde(default)]
    pub body: Option<String>,
}

impl PendingRequest {
    pub fn query(&self, key: &str) -> Option<String> {
        query_param(&self.url, key)
    }
}

pub type HookHit = PendingRequest;

#[derive(Clone, Debug, Deserialize)]
pub struct PageInfo {
    pub index: u32,
    pub id: u32,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FrameInfo {
    pub id: u32,
    pub url: String,
    #[serde(default)]
    pub parent: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ImageInfo {
    pub kind: String,
    #[serde(default)]
    pub selector: String,
    #[serde(default, rename = "class")]
    pub class_name: String,
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub bytes: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MediaInfo {
    pub kind: String,
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

/// Current main-document outcome, independent of the CLI process exit code.
#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PageResult {
    Content,
    Empty,
    Challenge,
    AccessDenied,
    RateLimited,
    HttpError,
    NetworkError,
    RenderError,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Nav {
    /// None only when using an older engine that has no classifier.
    #[serde(default)]
    pub page_result: Option<PageResult>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub headers: HeaderMap,
}

/// HTTP outcome only. A document still needs application-level content checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationStatus {
    Document,
    Redirect,
    Challenge,
    Denied,
    RateLimited,
    HttpError,
    NoResponse,
}

impl Nav {
    /// A challenge is not a document, even when its HTTP status is 200.
    pub fn disposition(&self) -> NavigationStatus {
        use NavigationStatus::*;
        if self
            .headers
            .get("cf-mitigated")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("challenge"))
        {
            return Challenge;
        }
        match self.status {
            0 => NoResponse,
            200..=299 => Document,
            300..=399 => Redirect,
            401 | 403 => Denied,
            429 => RateLimited,
            _ => HttpError,
        }
    }

    pub fn success(&self) -> bool {
        self.ok
            && matches!(
                self.disposition(),
                NavigationStatus::Document | NavigationStatus::Redirect
            )
    }
}

#[test]
fn navigation_classifies_before_content_extraction() {
    let mut nav = Nav {
        page_result: None,
        ok: true,
        status: 200,
        url: String::new(),
        headers: HeaderMap::default(),
    };
    assert!(nav.success());
    nav.headers.items.push(("Cf-Mitigated".into(), "challenge".into()));
    assert_eq!(nav.disposition(), NavigationStatus::Challenge);
    assert!(!nav.success());
    nav.headers.items.clear();
    nav.status = 403;
    assert_eq!(nav.disposition(), NavigationStatus::Denied);
    nav.status = 429;
    assert_eq!(nav.disposition(), NavigationStatus::RateLimited);
}

#[derive(Clone, Debug, Deserialize)]
pub struct DownloadTask {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub received: u64,
    #[serde(default)]
    pub total: u64,
}

impl DownloadTask {
    pub fn done(&self) -> bool {
        self.state == "completed"
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreamEvent {
    pub id: u32,
    pub kind: String,
    pub url: String,
    pub phase: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub event: String,
}

impl StreamEvent {
    pub fn is_ws(&self) -> bool {
        self.kind.eq_ignore_ascii_case("ws")
    }
    pub fn is_sse(&self) -> bool {
        self.kind.eq_ignore_ascii_case("sse")
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct HookRule {
    pub id: u32,
    pub url: String,
    pub action: String,
    #[serde(default)]
    pub resource: String,
    #[serde(default, rename = "match")]
    pub match_kind: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
}

pub(crate) fn parse_json<T: for<'de> Deserialize<'de>>(raw: &str, what: &str) -> crate::Result<T> {
    serde_json::from_str(raw).map_err(|err| crate::Error {
        kind: crate::ErrorKind::Internal,
        message: format!("{what}: {err}; json={raw}"),
    })
}

pub fn origin_storage(raw: &str) -> crate::Result<BTreeMap<String, BTreeMap<String, String>>> {
    parse_json(raw, "storage")
}

pub fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    for part in q.split('&') {
        let (k, v) = part.split_once('=')?;
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_object_and_pairs() {
        let obj: HeaderMap = serde_json::from_str(r#"{"A":"1","B":"2"}"#).unwrap();
        assert_eq!(obj.get("a"), Some("1"));
        let arr: HeaderMap = serde_json::from_str(r#"[["X-Lp","1"],["Accept","*/*"]]"#).unwrap();
        assert_eq!(arr.get("x-lp"), Some("1"));
    }

    #[test]
    fn pending_and_http_record() {
        let p: PendingRequest = serde_json::from_str(
            r#"{"id":3,"method":"GET","url":"https://x/a","type":"fetch","headers":[["H","v"]],"body":"q"}"#,
        )
        .unwrap();
        assert_eq!(p.id, 3);
        assert_eq!(p.headers.get("h"), Some("v"));
        let r: HttpRecord = serde_json::from_str(
            r#"{"id":1,"method":"POST","url":"https://x","type":"xhr","status":200,"reqHeaders":{"C":"1"},"reqBody":"{}","resBody":"ok"}"#,
        )
        .unwrap();
        assert!(r.is_xhr());
        assert_eq!(r.req_body.as_deref(), Some("{}"));
    }
}
