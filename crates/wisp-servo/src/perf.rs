//! Opt-in, owner-local counters. No input, URL, page text, headers or script is collected.
use std::{cell::RefCell, collections::BTreeMap, time::Instant};

type Counters = BTreeMap<&'static str, u64>;
thread_local! {
    static TOTALS: RefCell<Option<Counters>> = const {RefCell::new(None)};
}

pub struct Trace;
impl Trace {
    pub(crate) fn start() -> Self {
        if std::env::var_os("WISP_PERF_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
            TOTALS.with_borrow_mut(|v| *v = Some(Counters::new()));
        }
        Self
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        if let Some(data) = TOTALS.take() {
            eprintln!(
                "WISP_PERF {}",
                serde_json::to_string(&data).unwrap_or_default()
            );
        }
    }
}
pub fn enabled() -> bool {
    TOTALS.with_borrow(|v| v.is_some())
}
pub fn add(key: &'static str, amount: u64) {
    TOTALS.with_borrow_mut(|slot| {
        if let Some(map) = slot {
            *map.entry(key).or_default() += amount;
        }
    });
}
pub(crate) fn gauge(key: &'static str, value: u64) {
    TOTALS.with_borrow_mut(|slot| {
        if let Some(map) = slot {
            map.insert(key, value);
        }
    });
}
pub fn peak(key: &'static str, value: u64) {
    TOTALS.with_borrow_mut(|slot| {
        if let Some(map) = slot {
            let old = map.entry(key).or_default();
            *old = (*old).max(value);
        }
    });
}
#[must_use]
pub struct Span(&'static str, Option<Instant>);
pub fn span(key: &'static str) -> Span {
    Span(key, enabled().then(Instant::now))
}
impl Drop for Span {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            add(self.0, t.elapsed().as_micros() as u64);
        }
    }
}

/// PerformanceNavigationTiming is optional. Unexposed phases stay absent.
pub async fn navigation(tab: &crate::Tab, host: &crate::Host, end: Instant) {
    if !enabled() {
        return;
    }
    if let Ok(values) = tab
        .json_async::<BTreeMap<String, u64>>(host, end, include_str!("timings.js"))
        .await
    {
        for k in [
            "resource_count",
            "resource_transfer_bytes",
            "dns_us",
            "connection_us",
            "tls_us",
            "ttfb_us",
            "download_us",
            "dom_interactive_us",
            "dom_ready_us",
            "load_complete_us",
        ] {
            if let Some(v) = values.get(k) {
                add(k, *v);
            }
        }
    }
}
