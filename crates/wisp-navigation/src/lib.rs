//! In-process, bounded handoff between Servo's fetch callback and the owner.
//! Retains no captured URL, headers, credentials or response body.
#![forbid(unsafe_code)]
use servo_base::id::WebViewId;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{LazyLock, Mutex};
use url::{Position, Url};

static HASH: LazyLock<RandomState> = LazyLock::new(RandomState::new);
static SLOTS: LazyLock<Mutex<HashMap<WebViewId, Slot>>> = LazyLock::new(Default::default);

fn url_key(url: &Url) -> u64 {
    HASH.hash_one(&url[..Position::AfterQuery])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Http { status: u16, challenge: bool },
    NetworkError,
}
#[derive(Default)]
struct Slot {
    fixture: Option<std::sync::Arc<FixtureHeaders>>,
    current: Option<u128>,
    result: Option<(u64, Outcome)>,
}
impl Slot {
    fn start(&mut self, request: u128) {
        self.current = Some(request);
        self.result = None;
    }
    fn finish(&mut self, request: u128, url: &Url, outcome: Outcome) {
        if self.current == Some(request) {
            self.result = Some((url_key(url), outcome));
        }
    }
    fn read(&self, url: &Url) -> Option<Outcome> {
        self.result
            .filter(|(key, _)| *key == url_key(url))
            .map(|(_, v)| v)
    }
}
/// Only caller-provided compatibility fields; never copy observed request headers.
#[derive(Default)]
pub struct FixtureHeaders {
    pub language: Option<String>,
    pub hints: Option<[String; 4]>,
}

pub fn loopback(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
}
pub fn fixture_headers(view: WebViewId, url: &Url) -> Option<std::sync::Arc<FixtureHeaders>> {
    if !loopback(url) {
        return None;
    }
    slots().get(&view)?.fixture.clone()
}

/// A tab owns exactly one registration; a late network event never creates a slot.
pub struct Registration(WebViewId);
impl Registration {
    /// Servo posts NewWebView before returning the ID. Publish the registration
    /// before a network thread can process the very first document request.
    /// The closure must only construct the view, never pump events or await I/O.
    pub fn create<T>(build: impl FnOnce() -> (WebViewId, T)) -> (Self, T) {
        Self::with_fixture(build, None)
    }
    pub fn with_fixture<T>(
        build: impl FnOnce() -> (WebViewId, T),
        fixture: Option<std::sync::Arc<FixtureHeaders>>,
    ) -> (Self, T) {
        let mut registry = slots();
        let (id, view) = build();
        registry.insert(
            id,
            Slot {
                fixture,
                ..Default::default()
            },
        );
        (Self(id), view)
    }
    pub fn reset(&self) {
        if let Some(slot) = slots().get_mut(&self.0) {
            slot.current = None;
            slot.result = None;
        }
    }
    pub fn read(&self, url: &Url) -> Option<Outcome> {
        slots().get(&self.0)?.read(url)
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        slots().remove(&self.0);
    }
}
fn slots() -> std::sync::MutexGuard<'static, HashMap<WebViewId, Slot>> {
    SLOTS.lock().unwrap_or_else(|p| p.into_inner())
}
pub fn begin(view: WebViewId, request: u128) {
    if let Some(slot) = slots().get_mut(&view) {
        slot.start(request);
    }
}
pub fn observe(view: WebViewId, request: u128, url: &Url, outcome: Outcome) {
    if let Some(slot) = slots().get_mut(&view) {
        slot.finish(request, url, outcome);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_current_request_at_the_committed_url_matches() {
        let mut slot = Slot::default();
        let a = Url::parse("http://127.0.0.1/a").unwrap();
        let b = a.join("b").unwrap();
        let accepted = Outcome::Http {
            status: 201,
            challenge: false,
        };
        slot.start(1);
        slot.start(2);
        slot.finish(1, &a, accepted);
        assert_eq!(slot.read(&a), None);
        slot.finish(2, &b, accepted);
        assert_eq!(slot.read(&a), None);
        assert_eq!(slot.read(&b.join("#section").unwrap()), Some(accepted));
        slot.start(3);
        assert_eq!(slot.read(&b), None);
        slot.finish(3, &b, Outcome::NetworkError);
        slot.finish(2, &b, accepted);
        assert_eq!(slot.read(&b), Some(Outcome::NetworkError));
    }
}
