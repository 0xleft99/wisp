//! Browser-independent public values. Never expose a native pointer or engine object.
mod fingerprint;
pub use fingerprint::*;
use serde::{Deserialize, Serialize};
use std::{fmt, time::Duration};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ErrorKind {
    Invalid,
    Timeout,
    Cancelled,
    Closed,
    Busy,
    Navigate,
    Eval,
    Input,
    Unsupported,
    Internal,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}
impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct PageId(pub u64);
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Config {
    pub timeout: Duration,
    pub width: u32,
    pub height: u32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            width: 1280,
            height: 800,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub javascript: bool,
    pub layout: bool,
    pub trusted_input: bool,
    pub response_headers: bool,
    pub protocol: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    /// Index into Document::nodes, or None at a semantic root.
    pub parent: Option<usize>,
    pub role: String,
    pub name: String,
    pub rect: Rect,
    pub actionable: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub url: String,
    pub title: String,
    pub text: String,
    pub markdown: String,
    pub nodes: Vec<Node>,
    pub ready: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub url: String,
    pub status: u16,
    pub body: String,
}

/// Main-document outcome. A loaded error page is never classified as useful content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageResult {
    Loading,
    Content,
    Empty,
    Unverified,
    AccessDenied,
    Challenge,
    RateLimited,
    HttpError,
    NetworkError,
    RenderError,
}

impl Document {
    /// Nodes are stored in document order. Traverse without duplicating subtrees.
    pub fn children(&self, parent: Option<usize>) -> impl Iterator<Item = (usize, &Node)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, node)| node.parent == parent)
    }
    pub fn actions(&self) -> impl Iterator<Item = (usize, &Node)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.actionable)
    }
}

/// Status and visible content read together on the engine owner thread.
/// Only a verified, non-empty document has a payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRead {
    pub nav: Nav,
    pub outcome: PageResult,
    pub document: Option<Document>,
}

/// Servo's native load state is not an HTTP status.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadPhase {
    Started,
    HeadParsed,
    Complete,
    Stopped,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PageEvent {
    Load { phase: LoadPhase },
    DocumentRequest { redirect: bool },
    History { entries: usize, current: usize },
    UrlChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventBatch {
    /// Older events discarded since the previous drain.
    pub dropped: u64,
    pub events: Vec<PageEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Nav {
    pub url: Option<String>,
    pub phase: LoadPhase,
    pub completed_loads: u64,
    pub document_requests: u64,
    pub redirect_requests: u64,
    pub history_entries: usize,
    /// None when the embedder has not received authoritative response metadata.
    pub status: Option<u16>,
    #[serde(default)]
    pub network_error: bool,
    #[serde(default)]
    pub challenge: bool,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationStatus {
    NetworkError,
    Challenge,
    Unknown,
    Document,
    Redirect,
    Denied,
    RateLimited,
    HttpError,
}
impl NavigationStatus {
    pub fn from_status(status: Option<u16>) -> Self {
        match status {
            Some(200..=299) => Self::Document,
            Some(300..=399) => Self::Redirect,
            Some(401 | 403) => Self::Denied,
            Some(429) => Self::RateLimited,
            Some(400..=599) => Self::HttpError,
            _ => Self::Unknown,
        }
    }
}
impl Nav {
    pub fn disposition(&self) -> NavigationStatus {
        if self.network_error {
            return NavigationStatus::NetworkError;
        }
        if self.challenge {
            return NavigationStatus::Challenge;
        }
        NavigationStatus::from_status(self.status)
    }
}
impl Response {
    pub fn disposition(&self) -> NavigationStatus {
        NavigationStatus::from_status(Some(self.status))
    }
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_str(&self.body).map_err(|e| Error::new(ErrorKind::Invalid, e.to_string()))
    }
}

impl Nav {
    /// A None verdict means that a DOM check is still required, not automatic success.
    pub fn transport_result(&self) -> Option<PageResult> {
        use NavigationStatus as S;
        Some(match self.disposition() {
            S::NetworkError => PageResult::NetworkError,
            S::Challenge => PageResult::Challenge,
            S::Denied => PageResult::AccessDenied,
            S::RateLimited => PageResult::RateLimited,
            S::HttpError => PageResult::HttpError,
            _ if self.phase == LoadPhase::Stopped => PageResult::RenderError,
            _ if self.phase != LoadPhase::Complete => PageResult::Loading,
            S::Unknown
                if self
                    .url
                    .as_deref()
                    .is_some_and(|u| u.starts_with("http:") || u.starts_with("https:")) =>
            {
                PageResult::Unverified
            }
            S::Redirect => PageResult::Unverified,
            _ => return None,
        })
    }
}

impl PageResult {
    pub fn is_content(self) -> bool {
        self == Self::Content
    }
    pub fn is_empty(self) -> bool {
        self == Self::Empty
    }
    pub fn is_denied(self) -> bool {
        self == Self::AccessDenied
    }
    pub fn is_challenge(self) -> bool {
        self == Self::Challenge
    }
    pub fn is_rate_limited(self) -> bool {
        self == Self::RateLimited
    }
    pub fn is_error(self) -> bool {
        !matches!(self, Self::Content | Self::Loading | Self::Empty)
    }
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn error_for_status(self) -> Result<Self> {
        if self.is_success() {
            return Ok(self);
        }
        let outcome = match self.status {
            401 | 403 => PageResult::AccessDenied,
            429 => PageResult::RateLimited,
            300..=399 => PageResult::Unverified,
            _ => PageResult::HttpError,
        };
        Err(Error::page(outcome, Some(self.status)))
    }
}

// Retain both public fields and exhaustive matches on ErrorKind. Only navigation
// errors emitted by the verified read boundary use this tagged diagnostic.
impl Error {
    pub fn page(outcome: PageResult, status: Option<u16>) -> Self {
        Self::new(
            ErrorKind::Navigate,
            format!("page outcome: {}", serde_json::json!([outcome, status])),
        )
    }
    fn page_info(&self) -> Option<(PageResult, Option<u16>)> {
        if self.kind != ErrorKind::Navigate {
            return None;
        }
        serde_json::from_str(self.message.strip_prefix("page outcome: ")?).ok()
    }
    pub fn status(&self) -> Option<u16> {
        self.page_info()?.1
    }
    pub fn outcome(&self) -> Option<PageResult> {
        Some(self.page_info()?.0)
    }
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
    pub fn is_timeout(&self) -> bool {
        self.kind == ErrorKind::Timeout
    }
    pub fn is_closed(&self) -> bool {
        self.kind == ErrorKind::Closed
    }
    pub fn is_denied(&self) -> bool {
        self.outcome() == Some(PageResult::AccessDenied)
    }
    pub fn is_challenge(&self) -> bool {
        self.outcome() == Some(PageResult::Challenge)
    }
    pub fn is_rate_limited(&self) -> bool {
        self.outcome() == Some(PageResult::RateLimited)
    }
    pub fn is_network(&self) -> bool {
        self.outcome() == Some(PageResult::NetworkError)
    }
}
