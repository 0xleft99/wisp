//! Wisp: Rust bindings for the in-process Lightpanda (Zig) engine.
//! Links the engine as a shared library — it does not spawn `lightpanda.exe`.
//!
//! Compile-time engine link: `auto` (default) uses a kernel already on the
//! machine; `system` never builds one; `bundled` always builds/copies it.
//! Calls stay `Browser::launch` / `shared` / `Hub` / `tab`.
//! HTTP is the engine (`page.req` / `page.http()`), not reqwest. Env is
//! `page.patch(Patch::site(url))` — typed, no Node.
//! Protocol mode (`Browser::protocol` / `Session::protocol`) keeps the
//! fingerprint and TLS stack. Hot path is HTTP. [`Browser::play`] runs an
//! already-fetched HTML body at that origin and does not follow the next
//! document navigation. [`Browser::ensure_origin_html`] commits that host
//! with a stub (no live SPA). One isolate per process (`Hub::protocol`);
//! do not `launch()` per request. Different businesses are [`Fleet`]: one
//! OS process and one isolate each, because the fingerprint, timezone and
//! HTTP/2 profile are process-global.
//!
//! ```ignore
//! use wisp::{Browser, Hook};
//!
//! let mut page = Browser::launch()?;
//! page.add_cookies("example.com", "sid=1; token=abc")?;
//! page.open("https://example.com/login")?;
//! let home = page.get("https://example.com/api")?;
//! page.post("https://example.com/up").bytes(b"cipher").send()?;
//!
//! let mut page = Browser::launch()?;
//! page.open("https://example.com")?;
//! page.hook(r"oid=\d+").regex().pause().add()?;
//! page.open("https://example.com")?;
//! let req = page.wait_pending(8_000)?;
//! page.resume(req.id).add_header("X-Lp", "1").send()?;
//!
//! // same calls on a worker thread: `.await` or `.block()`
//! let page = Browser::spawn()?;
//! page.open("https://example.com").block()?;
//! let req = page.wait_pending(8_000).block()?;
//! page.resume(req.id).add_header("X-Lp", "1").send().block()?;
//! ```
//!
//! Each `Browser` is one session: cookie jar, Web Storage, proxy and extra
//! headers are isolated. Fingerprint JSON is stored per instance and re-applied
//! on each call (the engine overlay itself is process-wide).
//! V8 has thread affinity: keep a `Browser` on the thread that created it.
//! The embed kernel caps the isolate at 256MB (`LIGHTPANDA_V8_MAX_HEAP_MB`)
//! and loads images, stylesheets, iframes and workers unless explicitly limited.

use std::cell::UnsafeCell;
use std::ffi::CStr;
use std::fmt;
use std::marker::PhantomData;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::time::Instant;

mod async_api;
mod call;
mod cookie;
mod env;
mod fingerprint;
mod hook;
mod html;
mod http;
mod hub;
#[cfg(feature = "jsrpc")]
pub mod jsrpc;
mod locate;
mod net;
mod patch;
mod proc;
mod protocol;
mod query;
mod sample;
mod script;
mod session;
mod trace;
#[cfg(feature = "vision")]
pub mod vision;

pub use async_api::{
    block_on, join, join_all, AsyncBrowser, AsyncHookBuilder, AsyncReplyBuilder, AsyncRequest,
    AsyncResumeBuilder, Locator, LpFuture,
};
pub use call::{Call, Capture, XhrWatch};
pub use cookie::{Cookie, CookieInput};
pub use env::{runtime, session_file, EngineMode, RuntimeInfo};
pub use fingerprint::{
    Canvas, DeviceMemory, Fingerprint, Geo, Language, Locale, Preset, Screen, Timezone, Viewport,
    Webgl,
};
pub use hook::{
    Hook, HookAction, HookBuilder, MatchKind, Modify, ReplyBuilder, Resource, ResumeBuilder,
};
pub use html::{Html, HtmlNode};
pub use http::{Http, HttpResponse, HttpSpec, Multipart, RequestBuilder};
pub use hub::{Hub, Slot, SlotOpts, Tab};
#[cfg(feature = "jsrpc")]
pub use jsrpc::{Endpoint, JsRpc};
pub use locate::{By, Elem, Field, Rel};
pub use net::{
    query_param, DownloadTask, FrameInfo, HeaderMap, HookHit, HookRule, HttpRecord, ImageInfo,
    MediaInfo, Nav, NavigationStatus, PageInfo, PageResult, PendingRequest, StreamEvent,
};
pub use patch::{is_blank_url, origin_matches, Patch};
pub use proc::{enter_worker, worker_main, Business, BusinessOpts, Fleet};
pub use protocol::{Callback, Play, PlayOpts, PlayUntil, ORIGIN_STUB};
pub use query::{Captcha, PageFault, PageFaultKind, PageView};
pub use sample::{
    FingerprintExport, FingerprintSample, IterState, PageIterators, UaBrand, UserAgentData,
};
pub use script::Script;
pub use serde_json::json;
pub use session::Session;
pub use trace::{
    AccessKind, EnvAccess, EnvView, Failure, FailureKind, HttpMsg, MediaItem, MediaKind, Realm,
    ScriptEvent, ScriptKind, Trace,
};
#[cfg(feature = "vision")]
pub use vision::{
    find_patch, gap_left, restore_png, slide_gap, Gap, Glyph, GlyphReader, PatchHit, Siglip,
};

const LP_OK: c_int = 0;
const LP_ERR_INVALID: c_int = 1;
const LP_ERR_FINGERPRINT: c_int = 2;
const LP_ERR_NAVIGATE: c_int = 3;
const LP_ERR_EVAL: c_int = 4;
const LP_ERR_TIMEOUT: c_int = 5;
const LP_ERR_NO_PAGE: c_int = 6;
const LP_ERR_INTERNAL: c_int = 7;
const LP_ERR_NOT_FOUND: c_int = 8;

#[repr(C)]
pub(crate) struct LpBuf {
    ptr: *mut u8,
    len: usize,
}

impl Default for LpBuf {
    fn default() -> Self {
        Self {
            ptr: std::ptr::null_mut(),
            len: 0,
        }
    }
}

#[repr(C)]
struct LpRuntime {
    _private: [u8; 0],
}

pub(crate) mod sys {
    use super::{c_char, c_int, LpBuf, LpRuntime};

    #[cfg(not(lp_skip_native))]
    unsafe extern "C" {
        pub fn lp_runtime_new() -> *mut LpRuntime;
        pub fn lp_runtime_free(rt: *mut LpRuntime);
        pub fn lp_last_error(rt: *const LpRuntime) -> *const c_char;
        pub fn lp_set_wait_ms(rt: *mut LpRuntime, wait_ms: u32) -> c_int;
        pub fn lp_set_user_agent(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_set_fingerprint(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_clear_fingerprint(rt: *mut LpRuntime) -> c_int;
        pub fn lp_add_inject_script(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_new_session(rt: *mut LpRuntime) -> c_int;
        pub fn lp_set_proxy(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_set_extra_header(
            rt: *mut LpRuntime,
            nptr: *const u8,
            nlen: usize,
            vptr: *const u8,
            vlen: usize,
        ) -> c_int;
        pub fn lp_clear_extra_headers(rt: *mut LpRuntime) -> c_int;
        pub fn lp_cookies(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_set_cookies(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_clear_cookies(rt: *mut LpRuntime) -> c_int;
        pub fn lp_storage(rt: *mut LpRuntime, kind: c_int, out: *mut LpBuf) -> c_int;
        pub fn lp_set_storage(rt: *mut LpRuntime, kind: c_int, ptr: *const u8, len: usize)
            -> c_int;
        pub fn lp_clear_storage(rt: *mut LpRuntime, kind: c_int) -> c_int;
        pub fn lp_session(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_set_session(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_goto(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_goto_ex(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            timeout_ms: u32,
            wait_until: c_int,
        ) -> c_int;
        pub fn lp_wait_script(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            timeout_ms: u32,
        ) -> c_int;
        pub fn lp_wait_selector(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            timeout_ms: u32,
        ) -> c_int;
        pub fn lp_click(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_fill(
            rt: *mut LpRuntime,
            sptr: *const u8,
            slen: usize,
            tptr: *const u8,
            tlen: usize,
        ) -> c_int;
        pub fn lp_press(
            rt: *mut LpRuntime,
            kptr: *const u8,
            klen: usize,
            sptr: *const u8,
            slen: usize,
        ) -> c_int;
        pub fn lp_hover(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_scroll(rt: *mut LpRuntime, ptr: *const u8, len: usize, x: i32, y: i32) -> c_int;
        pub fn lp_scroll_into_view(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_select(
            rt: *mut LpRuntime,
            sptr: *const u8,
            slen: usize,
            vptr: *const u8,
            vlen: usize,
        ) -> c_int;
        pub fn lp_check(rt: *mut LpRuntime, ptr: *const u8, len: usize, checked: c_int) -> c_int;
        pub fn lp_set_files(
            rt: *mut LpRuntime,
            sptr: *const u8,
            slen: usize,
            pptr: *const u8,
            plen: usize,
        ) -> c_int;
        pub fn lp_set_dialog(
            rt: *mut LpRuntime,
            accept: c_int,
            ptr: *const u8,
            len: usize,
        ) -> c_int;
        pub fn lp_drag(
            rt: *mut LpRuntime,
            fptr: *const u8,
            flen: usize,
            tptr: *const u8,
            tlen: usize,
        ) -> c_int;
        pub fn lp_mouse_event(rt: *mut LpRuntime, typ: c_int, x: f64, y: f64) -> c_int;
        pub fn lp_mouse_selector(
            rt: *mut LpRuntime,
            typ: c_int,
            x: f64,
            y: f64,
            ptr: *const u8,
            len: usize,
        ) -> c_int;
        pub fn lp_pump(rt: *mut LpRuntime, ms: u32) -> c_int;
        pub fn lp_set_load_resources(
            rt: *mut LpRuntime,
            image: c_int,
            iframe: c_int,
            worker: c_int,
            stylesheet: c_int,
        ) -> c_int;
        pub fn lp_gc(rt: *mut LpRuntime) -> c_int;
        pub fn lp_heap_stats(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_eval(rt: *mut LpRuntime, ptr: *const u8, len: usize, out: *mut LpBuf) -> c_int;
        pub fn lp_eval_json(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_html(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_url(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_new_page(rt: *mut LpRuntime) -> c_int;
        pub fn lp_page_count(rt: *mut LpRuntime) -> c_int;
        pub fn lp_set_page(rt: *mut LpRuntime, index: u32) -> c_int;
        pub fn lp_close_page(rt: *mut LpRuntime) -> c_int;
        pub fn lp_pages(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_frames(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_set_frame(rt: *mut LpRuntime, frame_id: u32) -> c_int;
        pub fn lp_frame_selector(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_observe_requests(rt: *mut LpRuntime, on: c_int) -> c_int;
        pub fn lp_requests(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_request(rt: *mut LpRuntime, id: u32, out: *mut LpBuf) -> c_int;
        pub fn lp_clear_requests(rt: *mut LpRuntime) -> c_int;
        pub fn lp_trace_enable(rt: *mut LpRuntime) -> c_int;
        pub fn lp_trace_disable(rt: *mut LpRuntime) -> c_int;
        pub fn lp_trace_clear(rt: *mut LpRuntime) -> c_int;
        pub fn lp_trace_dump(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_trace_dump_dir(rt: *mut LpRuntime, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_images(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_image_bytes(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_medias(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_media_bytes(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_media_file(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_fetch(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            timeout_ms: u32,
            max_bytes: u32,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_download(
            rt: *mut LpRuntime,
            uptr: *const u8,
            ulen: usize,
            pptr: *const u8,
            plen: usize,
            timeout_ms: u32,
        ) -> c_int;
        pub fn lp_http(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out_meta: *mut LpBuf,
            out_body: *mut LpBuf,
        ) -> c_int;
        pub fn lp_nav(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_set_download(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            mode: c_int,
        ) -> c_int;
        pub fn lp_downloads(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_streams(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_clear_streams(rt: *mut LpRuntime) -> c_int;
        pub fn lp_capture(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            out: *mut LpBuf,
        ) -> c_int;
        pub fn lp_hook_add(
            rt: *mut LpRuntime,
            ptr: *const u8,
            len: usize,
            out_id: *mut u32,
        ) -> c_int;
        pub fn lp_hook_clear(rt: *mut LpRuntime) -> c_int;
        pub fn lp_hooks(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_hook_pending(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_hook_hits(rt: *mut LpRuntime, out: *mut LpBuf) -> c_int;
        pub fn lp_hook_continue(rt: *mut LpRuntime, id: u32, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_hook_fulfill(rt: *mut LpRuntime, id: u32, ptr: *const u8, len: usize) -> c_int;
        pub fn lp_hook_fail(rt: *mut LpRuntime, id: u32) -> c_int;
        pub fn lp_buf_free(buf: LpBuf);
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_runtime_new() -> *mut LpRuntime {
        std::ptr::null_mut()
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_runtime_free(_rt: *mut LpRuntime) {}

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_last_error(_rt: *const LpRuntime) -> *const c_char {
        c"native Lightpanda library was not linked (LIGHTPANDA_SKIP_BUILD)".as_ptr()
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_wait_ms(_rt: *mut LpRuntime, _wait_ms: u32) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_user_agent(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_fingerprint(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_fingerprint(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_add_inject_script(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_goto(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_wait_script(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _timeout_ms: u32,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_mouse_event(_rt: *mut LpRuntime, _typ: c_int, _x: f64, _y: f64) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_mouse_selector(
        _rt: *mut LpRuntime,
        _typ: c_int,
        _x: f64,
        _y: f64,
        _ptr: *const u8,
        _len: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_pump(_rt: *mut LpRuntime, _ms: u32) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_load_resources(
        _rt: *mut LpRuntime,
        _image: c_int,
        _iframe: c_int,
        _worker: c_int,
        _stylesheet: c_int,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_gc(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_heap_stats(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_eval(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_html(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_url(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_buf_free(_buf: LpBuf) {}

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_new_session(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_proxy(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_extra_header(
        _rt: *mut LpRuntime,
        _nptr: *const u8,
        _nlen: usize,
        _vptr: *const u8,
        _vlen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_extra_headers(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_cookies(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_cookies(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_cookies(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_storage(_rt: *mut LpRuntime, _kind: c_int, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_storage(
        _rt: *mut LpRuntime,
        _kind: c_int,
        _ptr: *const u8,
        _len: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_storage(_rt: *mut LpRuntime, _kind: c_int) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_goto_ex(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _timeout_ms: u32,
        _wait_until: c_int,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_wait_selector(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _timeout_ms: u32,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_click(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_fill(
        _rt: *mut LpRuntime,
        _sptr: *const u8,
        _slen: usize,
        _tptr: *const u8,
        _tlen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_press(
        _rt: *mut LpRuntime,
        _kptr: *const u8,
        _klen: usize,
        _sptr: *const u8,
        _slen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_eval_json(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_new_page(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_page_count(_rt: *mut LpRuntime) -> c_int {
        0
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_page(_rt: *mut LpRuntime, _index: u32) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_close_page(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_pages(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_frames(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_frame(_rt: *mut LpRuntime, _frame_id: u32) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_frame_selector(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_observe_requests(_rt: *mut LpRuntime, _on: c_int) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_requests(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_request(_rt: *mut LpRuntime, _id: u32, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_requests(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_trace_enable(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_trace_disable(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_trace_clear(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_trace_dump(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_images(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_image_bytes(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_medias(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_media_bytes(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_media_file(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_capture(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _x: f32,
        _y: f32,
        _w: f32,
        _h: f32,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_add(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out_id: *mut u32,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_clear(_rt: *mut LpRuntime) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hooks(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_pending(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_hits(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_continue(
        _rt: *mut LpRuntime,
        _id: u32,
        _ptr: *const u8,
        _len: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_fulfill(
        _rt: *mut LpRuntime,
        _id: u32,
        _ptr: *const u8,
        _len: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hook_fail(_rt: *mut LpRuntime, _id: u32) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_session(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_session(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_hover(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_scroll(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _x: i32,
        _y: i32,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_scroll_into_view(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_select(
        _rt: *mut LpRuntime,
        _sptr: *const u8,
        _slen: usize,
        _vptr: *const u8,
        _vlen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_check(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _checked: c_int,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_files(
        _rt: *mut LpRuntime,
        _sptr: *const u8,
        _slen: usize,
        _pptr: *const u8,
        _plen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_dialog(
        _rt: *mut LpRuntime,
        _accept: c_int,
        _ptr: *const u8,
        _len: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_drag(
        _rt: *mut LpRuntime,
        _fptr: *const u8,
        _flen: usize,
        _tptr: *const u8,
        _tlen: usize,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_trace_dump_dir(_rt: *mut LpRuntime, _ptr: *const u8, _len: usize) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_fetch(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _timeout_ms: u32,
        _max_bytes: u32,
        _out: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_download(
        _rt: *mut LpRuntime,
        _uptr: *const u8,
        _ulen: usize,
        _pptr: *const u8,
        _plen: usize,
        _timeout_ms: u32,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_http(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _out_meta: *mut LpBuf,
        _out_body: *mut LpBuf,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_nav(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_set_download(
        _rt: *mut LpRuntime,
        _ptr: *const u8,
        _len: usize,
        _mode: c_int,
    ) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_downloads(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_streams(_rt: *mut LpRuntime, _out: *mut LpBuf) -> c_int {
        7
    }

    #[cfg(lp_skip_native)]
    pub unsafe fn lp_clear_streams(_rt: *mut LpRuntime) -> c_int {
        7
    }
}

/// Navigation settle event. `0` in the C ABI is `Load`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WaitUntil {
    Load = 0,
    DomContentLoaded = 1,
    NetworkAlmostIdle = 2,
    NetworkIdle = 3,
    Done = 4,
}

/// Explicit document resource mask. Normal navigation loads all four; use none() to opt out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resources {
    pub image: bool,
    pub iframe: bool,
    pub worker: bool,
    pub stylesheet: bool,
}

impl Resources {
    pub const fn none() -> Self {
        Self {
            image: false,
            iframe: false,
            worker: false,
            stylesheet: false,
        }
    }

    pub const fn all() -> Self {
        Self {
            image: true,
            iframe: true,
            worker: true,
            stylesheet: true,
        }
    }

    pub fn images(mut self, on: bool) -> Self {
        self.image = on;
        self
    }

    pub fn iframes(mut self, on: bool) -> Self {
        self.iframe = on;
        self
    }

    pub fn workers(mut self, on: bool) -> Self {
        self.worker = on;
        self
    }

    pub fn stylesheets(mut self, on: bool) -> Self {
        self.stylesheet = on;
        self
    }
}

/// V8 isolate heap snapshot from [`Browser::heap_stats`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapStats {
    pub used: u64,
    pub total: u64,
    pub limit: u64,
    pub physical: u64,
    pub external: u64,
    pub malloced: u64,
    /// Process RSS on Linux (`VmRSS`). `0` on other platforms and older engines.
    pub rss: u64,
}

impl HeapStats {
    fn from_json(raw: &str) -> Self {
        let v: serde_json::Value = serde_json::from_str(raw).unwrap_or(serde_json::Value::Null);
        Self {
            used: v.get("used").and_then(|x| x.as_u64()).unwrap_or(0),
            total: v.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
            limit: v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0),
            physical: v.get("physical").and_then(|x| x.as_u64()).unwrap_or(0),
            external: v.get("external").and_then(|x| x.as_u64()).unwrap_or(0),
            malloced: v.get("malloced").and_then(|x| x.as_u64()).unwrap_or(0),
            rss: v.get("rss").and_then(|x| x.as_u64()).unwrap_or(0),
        }
    }
}

/// Per-call navigation options. `timeout_ms == 0` uses `set_wait_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GotoOptions {
    pub timeout_ms: u32,
    pub wait_until: WaitUntil,
}

impl GotoOptions {
    pub const fn new(timeout_ms: u32, wait_until: WaitUntil) -> Self {
        Self {
            timeout_ms,
            wait_until,
        }
    }

    pub const fn ms(timeout_ms: u32) -> Self {
        Self::new(timeout_ms, WaitUntil::Load)
    }
}

impl Default for GotoOptions {
    fn default() -> Self {
        Self::ms(0)
    }
}

impl Default for WaitUntil {
    fn default() -> Self {
        Self::Load
    }
}

/// `localStorage` (0) or `sessionStorage` (1). Isolated per `Browser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StorageKind {
    Local = 0,
    Session = 1,
}

/// Element box from `getBoundingClientRect` (CSS pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// CSS-pixel clip for `Browser::capture`. Width/height 0 means the full element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }
    }
}

/// `fetch_bytes` / `download`. `timeout_ms == 0` uses 60s (fetch) or 180s (download).
/// `max_bytes == 0` uses 64MB for `fetch_bytes` and 512MB for `download`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchOptions {
    pub timeout_ms: u32,
    pub max_bytes: u32,
}

/// How `set_download_dir` names files on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rename {
    Overwrite,
    Unique,
    Guid,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 0,
            max_bytes: 0,
        }
    }
}

/// In-process browser. Not `Send` / `Sync`: V8 must stay on one thread.
pub struct Browser {
    raw: *mut LpRuntime,
    snap: UnsafeCell<Option<Box<trace::TraceSnap>>>,
    user_data: Option<PathBuf>,
    #[cfg(feature = "jsrpc")]
    jsrpc: Option<JsRpc>,
    _not_send: PhantomData<*const ()>,
}

pub struct BrowserBuilder {
    fingerprint: Option<Fingerprint>,
    user_agent: Option<String>,
    headers: Vec<(String, String)>,
    cookies: Vec<Cookie>,
    proxy: Option<String>,
    wait_ms: Option<u32>,
    observe: bool,
    protocol: bool,
    inject: Vec<String>,
    user_data: Option<PathBuf>,
    resources: Option<Resources>,
}

impl Default for BrowserBuilder {
    fn default() -> Self {
        Self {
            fingerprint: None,
            user_agent: None,
            headers: Vec::new(),
            cookies: Vec::new(),
            proxy: None,
            wait_ms: None,
            observe: false,
            protocol: false,
            inject: Vec::new(),
            user_data: None,
            resources: None,
        }
    }
}

impl BrowserBuilder {
    pub fn fingerprint(mut self, fp: Fingerprint) -> Self {
        self.fingerprint = Some(fp);
        self
    }

    #[cfg(feature = "fp-win")]
    pub fn firefox_win(self) -> Self {
        self.fingerprint(Fingerprint::firefox_win())
    }

    #[cfg(feature = "fp-mac")]
    pub fn firefox_mac(self) -> Self {
        self.fingerprint(Fingerprint::firefox_mac())
    }

    #[cfg(feature = "fp-mac")]
    pub fn safari_mac(self) -> Self {
        self.fingerprint(Fingerprint::safari_mac())
    }

    /// Random Windows machine. Same platform as [`Browser::defaults`].
    #[cfg(feature = "fp-win")]
    pub fn random(self) -> Self {
        self.fingerprint(Fingerprint::random())
    }
}

macro_rules! fingerprint_shortcuts {
    ($($name:ident),+ $(,)?) => {
        impl BrowserBuilder {
            $(
                pub fn $name(self) -> Self {
                    self.fingerprint(Fingerprint::$name())
                }
            )+
        }
    };
}

#[cfg(feature = "fp-win")]
fingerprint_shortcuts! {
    chrome_win,
    chrome_win_gtx1080,
    chrome_win_rtx3060,
    chrome_win_rtx4070,
    chrome_win_rtx4090,
    chrome_win_amd,
    chrome_win_intel,
    chrome_win_laptop,
    chrome_win_random,
}

#[cfg(feature = "fp-mac")]
fingerprint_shortcuts! {
    chrome_mac,
    chrome_mac_intel,
    chrome_mac_m1,
    chrome_mac_m2,
    chrome_mac_m3,
    chrome_mac_m4,
    chrome_mac_m5,
    chrome_mac_random,
}

#[cfg(feature = "fp-linux")]
fingerprint_shortcuts! {
    chrome_linux,
    chrome_linux_intel,
    chrome_linux_nvidia,
    chrome_linux_amd,
    chrome_linux_random,
}

impl BrowserBuilder {
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = Some(ua.into());
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.proxy = Some(proxy.into());
        self
    }

    /// `http://user:pass@host:port`. Same as putting userinfo in `proxy()`.
    pub fn proxy_auth(
        mut self,
        proxy: impl AsRef<str>,
        user: impl AsRef<str>,
        pass: impl AsRef<str>,
    ) -> Self {
        self.proxy = Some(embed_proxy_auth(
            proxy.as_ref(),
            user.as_ref(),
            pass.as_ref(),
        ));
        self
    }

    /// Persist cookies/storage to `{dir}/session.json` on drop; load if present.
    pub fn user_data(mut self, dir: impl Into<PathBuf>) -> Self {
        self.user_data = Some(dir.into());
        self
    }

    pub fn timeout_ms(mut self, wait_ms: u32) -> Self {
        self.wait_ms = Some(wait_ms);
        self
    }

    pub fn observe(mut self, on: bool) -> Self {
        self.observe = on;
        self
    }

    /// Override the normal image, iframe, worker and stylesheet policy.
    pub fn resources(mut self, resources: Resources) -> Self {
        self.resources = Some(resources);
        self
    }

    /// Fingerprint + TLS + cookie jar. HTTP is the session; no live `goto`.
    /// Use [`Browser::play`] only when a fetched body must run as a document.
    pub fn protocol(mut self) -> Self {
        crate::protocol::apply_env();
        self.protocol = true;
        self.observe = false;
        self.resources = Some(Resources::none());
        if self.wait_ms.is_none() {
            self.wait_ms = Some(8_000);
        }
        // Do not pin a document Accept on the whole session. That header is
        // applied to every request, including fetch(), and a document Accept
        // on a no-cors fetch is rejected by some captcha CDNs. Navigation,
        // images and fetch each set their own Accept.
        self
    }

    pub fn inject(mut self, script: impl Into<String>) -> Self {
        self.inject.push(script.into());
        self
    }

    pub fn cookie(mut self, cookie: Cookie) -> Self {
        self.cookies.push(cookie);
        self
    }

    /// Header `sid=1; token=abc` or `json!({ "uid": 123, "SESSDATA": "…" })`.
    pub fn cookies(mut self, domain: impl Into<String>, cookies: impl CookieInput) -> Self {
        let domain = domain.into();
        let list = cookies
            .to_cookies()
            .unwrap_or_else(|err| panic!("BrowserBuilder::cookies: {err}"));
        self.cookies.extend(list.into_iter().map(|c| {
            if c.domain.is_none() {
                c.for_site(&domain)
            } else {
                c
            }
        }));
        self
    }

    pub fn launch(self) -> Result<Browser> {
        let mut browser = Browser::new()?;
        if let Some(fp) = self.fingerprint {
            browser.set_fingerprint(fp)?;
        }
        if let Some(ua) = self.user_agent {
            browser.set_user_agent(&ua)?;
        }
        if let Some(ms) = self.wait_ms {
            browser.set_wait_ms(ms)?;
        }
        if let Some(proxy) = &self.proxy {
            browser.set_proxy(Some(proxy))?;
        }
        for (name, value) in &self.headers {
            browser.set_extra_header(name, value)?;
        }
        if !self.cookies.is_empty() {
            browser.set_cookies(&self.cookies)?;
        }
        for script in &self.inject {
            browser.add_inject_script(script)?;
        }
        if self.observe {
            browser.observe_requests(true)?;
        }
        if let Some(resources) = self.resources {
            browser.set_resources(resources)?;
        } else if self.protocol {
            browser.set_resources(Resources::none())?;
        }
        if let Some(dir) = self.user_data {
            let file = env::session_file(&dir);
            if file.is_file() {
                browser.load_session(&file)?;
            }
            let _ = std::fs::create_dir_all(&dir);
            browser.user_data = Some(dir);
        }
        Ok(browser)
    }

    /// Launch and open `url` in the browser.
    pub fn open(self, url: &str) -> Result<Browser> {
        let mut page = self.launch()?;
        page.open(url)?;
        Ok(page)
    }

    /// Engine on a dedicated thread. The handle is `Send`; use `.await` or `.block()`.
    pub fn spawn(self) -> Result<AsyncBrowser> {
        async_api::spawn_builder(self)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl Browser {
    pub fn new() -> Result<Self> {
        let raw = unsafe { sys::lp_runtime_new() };
        if raw.is_null() {
            return Err(Error {
                kind: ErrorKind::Internal,
                message: last_error(std::ptr::null_mut()),
            });
        }
        Ok(Self {
            raw,
            snap: Browser::empty_snap(),
            user_data: None,
            #[cfg(feature = "jsrpc")]
            jsrpc: None,
            _not_send: PhantomData,
        })
    }

    pub fn builder() -> BrowserBuilder {
        BrowserBuilder::default()
    }

    /// Windows Chrome desktop + `zh-CN` + 10s navigation timeout.
    /// `Accept-Language` comes from the fingerprint (`zh-CN,zh;q=0.9`), same as `navigator.languages`.
    pub fn defaults() -> BrowserBuilder {
        #[cfg(feature = "fp-win")]
        {
            BrowserBuilder::default()
                .fingerprint(Fingerprint::chrome_win().zh_cn())
                .timeout_ms(10_000)
        }
        #[cfg(not(feature = "fp-win"))]
        {
            BrowserBuilder::default()
                .fingerprint(Fingerprint::preset("chrome-win").zh_cn())
                .timeout_ms(10_000)
        }
    }

    /// `defaults().launch()`.
    pub fn launch() -> Result<Self> {
        Self::defaults().launch()
    }

    /// Same as `Browser::defaults().spawn()`.
    pub fn spawn() -> Result<AsyncBrowser> {
        Self::defaults().spawn()
    }

    /// Protocol mode: same fingerprint as [`defaults`], no SPA.
    pub fn protocol() -> Result<crate::Session> {
        Self::defaults().protocol().session()
    }

    /// 任务入口：进程里还没有引擎就起一份，有就复用。不要每次 `launch()`。
    pub fn shared() -> Result<crate::Slot> {
        crate::Hub::running()
    }

    /// `n` independent engine threads. Queue work on each, then `join_all`.
    pub fn pool(n: usize) -> Result<Vec<AsyncBrowser>> {
        (0..n.max(1)).map(|_| Self::defaults().spawn()).collect()
    }

    pub fn set_wait_ms(&mut self, wait_ms: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_set_wait_ms(self.raw, wait_ms) })
    }

    pub fn set_user_agent(&mut self, user_agent: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_set_user_agent(self.raw, user_agent.as_ptr(), user_agent.len()) })
    }

    pub fn set_fingerprint(&mut self, fingerprint: Fingerprint) -> Result<()> {
        let json = fingerprint.as_json();
        self.set_fingerprint_json(&json)
    }

    pub fn set_fingerprint_json(&mut self, json: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_set_fingerprint(self.raw, json.as_ptr(), json.len()) })
    }

    pub fn clear_fingerprint(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_clear_fingerprint(self.raw) })
    }

    /// Evaluate `script` when the next document's `<html>`/`<head>` is parsed.
    pub fn add_inject_script(&mut self, script: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_add_inject_script(self.raw, script.as_ptr(), script.len()) })
    }

    /// Drop cookies, Web Storage and pages. Fingerprint, proxy and extra
    /// headers stay on this instance.
    pub fn new_session(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_new_session(self.raw) })
    }

    /// HTTP(S) proxy URL, or `None` to clear. `http://user:pass@host:port` is ok.
    pub fn set_proxy(&mut self, proxy: Option<&str>) -> Result<()> {
        let (ptr, len) = match proxy {
            Some(p) => (p.as_ptr(), p.len()),
            None => (std::ptr::null(), 0),
        };
        self.ok(unsafe { sys::lp_set_proxy(self.raw, ptr, len) })
    }

    pub fn set_extra_header(&mut self, name: &str, value: &str) -> Result<()> {
        self.ok(unsafe {
            sys::lp_set_extra_header(
                self.raw,
                name.as_ptr(),
                name.len(),
                value.as_ptr(),
                value.len(),
            )
        })
    }

    pub fn clear_extra_headers(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_clear_extra_headers(self.raw) })
    }

    /// Cookie jar as a JSON array (`name`, `value`, `domain`, `path`, …).
    pub fn cookies(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_cookies(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn set_cookies_json(&mut self, json: &str) -> Result<()> {
        self.set_jar(json)
    }

    pub fn clear_cookies(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_clear_cookies(self.raw) })
    }

    /// Drop cookies and both storages, then `gc`. The document and injected
    /// scripts stay, so a long-running worker can take the next caller
    /// without rebuilding the page.
    pub fn reset_identity(&mut self) -> Result<()> {
        self.clear_cookies()?;
        self.clear_storage(None)?;
        self.gc()
    }

    /// Origin-keyed JSON object of `localStorage` or `sessionStorage`.
    pub fn storage(&mut self, kind: StorageKind) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_storage(self.raw, kind as c_int, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn set_storage_json(&mut self, kind: StorageKind, json: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_set_storage(self.raw, kind as c_int, json.as_ptr(), json.len()) })
    }

    /// `None` clears both local and session storage.
    /// Cookie jar + Web Storage + proxy + extra headers + UA + fingerprint.
    pub fn session_json(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_session(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn restore_session(&mut self, json: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_set_session(self.raw, json.as_ptr(), json.len()) })
    }

    pub fn save_session(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let json = self.session_json()?;
        std::fs::write(path, json).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })
    }

    pub fn load_session(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let json = std::fs::read_to_string(path).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        self.restore_session(&json)
    }

    pub fn clear_storage(&mut self, kind: Option<StorageKind>) -> Result<()> {
        let code = match kind {
            Some(k) => k as c_int,
            None => -1,
        };
        self.ok(unsafe { sys::lp_clear_storage(self.raw, code) })
    }

    /// Open `url` in the current tab. This loads a document.
    /// A protocol fetch that does not change the page is [`Self::get`].
    pub fn open(&mut self, url: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_goto(self.raw, url.as_ptr(), url.len()) })
    }

    pub fn open_with(&mut self, url: &str, opts: GotoOptions) -> Result<()> {
        self.ok(unsafe {
            sys::lp_goto_ex(
                self.raw,
                url.as_ptr(),
                url.len(),
                opts.timeout_ms,
                opts.wait_until as c_int,
            )
        })
    }

    pub fn open_until(&mut self, url: &str, wait_until: WaitUntil) -> Result<()> {
        self.open_with(url, GotoOptions::new(0, wait_until))
    }

    /// Pump the page until `script` is truthy, or `timeout_ms` elapses (`0` uses `set_wait_ms`).
    pub fn wait_script(&mut self, script: &str, timeout_ms: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_wait_script(self.raw, script.as_ptr(), script.len(), timeout_ms) })
    }

    /// Pump until `window.<name>` is a function. `name` is a dotted identifier chain.
    pub fn wait_function(&mut self, name: &str, timeout_ms: u32) -> Result<()> {
        let path = protocol::js_path(name)?;
        self.wait_script(&format!("typeof {path}===\"function\""), timeout_ms)
    }

    pub fn wait_selector(&mut self, selector: &str, timeout_ms: u32) -> Result<()> {
        self.ok(unsafe {
            sys::lp_wait_selector(self.raw, selector.as_ptr(), selector.len(), timeout_ms)
        })
    }

    pub fn click(&mut self, selector: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_click(self.raw, selector.as_ptr(), selector.len()) })
    }

    pub fn fill(&mut self, selector: &str, text: &str) -> Result<()> {
        self.ok(unsafe {
            sys::lp_fill(
                self.raw,
                selector.as_ptr(),
                selector.len(),
                text.as_ptr(),
                text.len(),
            )
        })
    }

    pub fn press(&mut self, key: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_press(self.raw, key.as_ptr(), key.len(), std::ptr::null(), 0) })
    }

    pub fn press_on(&mut self, selector: &str, key: &str) -> Result<()> {
        self.ok(unsafe {
            sys::lp_press(
                self.raw,
                key.as_ptr(),
                key.len(),
                selector.as_ptr(),
                selector.len(),
            )
        })
    }

    pub fn hover(&mut self, selector: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_hover(self.raw, selector.as_ptr(), selector.len()) })
    }

    /// Empty `selector` scrolls the window.
    pub fn scroll(&mut self, selector: Option<&str>, x: i32, y: i32) -> Result<()> {
        let (ptr, len) = match selector {
            Some(s) => (s.as_ptr(), s.len()),
            None => (std::ptr::null(), 0),
        };
        self.ok(unsafe { sys::lp_scroll(self.raw, ptr, len, x, y) })
    }

    pub fn scroll_into_view(&mut self, selector: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_scroll_into_view(self.raw, selector.as_ptr(), selector.len()) })
    }

    pub fn select(&mut self, selector: &str, value: &str) -> Result<()> {
        self.ok(unsafe {
            sys::lp_select(
                self.raw,
                selector.as_ptr(),
                selector.len(),
                value.as_ptr(),
                value.len(),
            )
        })
    }

    pub fn set_checked(&mut self, selector: &str, checked: bool) -> Result<()> {
        self.ok(unsafe {
            sys::lp_check(
                self.raw,
                selector.as_ptr(),
                selector.len(),
                if checked { 1 } else { 0 },
            )
        })
    }

    pub fn uncheck(&mut self, selector: &str) -> Result<()> {
        self.set_checked(selector, false)
    }

    pub fn check(&mut self, selector: &str) -> Result<()> {
        self.set_checked(selector, true)
    }

    pub fn scroll_by(&mut self, x: i32, y: i32) -> Result<()> {
        self.scroll(None, x, y)
    }

    pub fn set_file(&mut self, selector: &str, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref().to_string_lossy().into_owned();
        self.set_files(selector, &[path.as_str()])
    }

    /// `paths` is a JSON array of filesystem paths for `<input type=file>`.
    pub fn set_files(&mut self, selector: &str, paths: &[&str]) -> Result<()> {
        let json = serde_json::to_string(paths).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: err.to_string(),
        })?;
        self.ok(unsafe {
            sys::lp_set_files(
                self.raw,
                selector.as_ptr(),
                selector.len(),
                json.as_ptr(),
                json.len(),
            )
        })
    }

    /// Arm the next `alert` / `confirm` / `prompt`. One-shot.
    pub fn set_dialog(&mut self, accept: bool, prompt: Option<&str>) -> Result<()> {
        let (ptr, len) = match prompt {
            Some(s) => (s.as_ptr(), s.len()),
            None => (std::ptr::null(), 0),
        };
        self.ok(unsafe { sys::lp_set_dialog(self.raw, if accept { 1 } else { 0 }, ptr, len) })
    }

    pub fn accept_dialog(&mut self) -> Result<()> {
        self.set_dialog(true, None)
    }

    pub fn dismiss_dialog(&mut self) -> Result<()> {
        self.set_dialog(false, None)
    }

    /// HTML5 drag-and-drop: `dragstart` on `from`, `drop` on `to`.
    pub fn drag(&mut self, from: &str, to: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_drag(self.raw, from.as_ptr(), from.len(), to.as_ptr(), to.len()) })
    }

    pub fn rect(&mut self, selector: &str) -> Result<Rect> {
        let sel = serde_json::to_string(selector).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: err.to_string(),
        })?;
        let v = self.eval_value(&format!(
            "(function(){{var e=document.querySelector({sel});if(!e)return null;var r=e.getBoundingClientRect();return{{x:r.left,y:r.top,width:r.width,height:r.height}};}})()"
        ))?;
        if v.is_null() {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: format!("selector not found: {selector}"),
            });
        }
        Ok(Rect {
            x: v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0),
            y: v.get("y").and_then(|x| x.as_f64()).unwrap_or(0.0),
            width: v.get("width").and_then(|x| x.as_f64()).unwrap_or(0.0),
            height: v.get("height").and_then(|x| x.as_f64()).unwrap_or(0.0),
        })
    }

    fn pointer_drag(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) -> Result<()> {
        const STEPS: u32 = 16;
        self.mouse_move(x0, y0)?;
        self.mouse_down(x0, y0)?;
        for i in 1..=STEPS {
            let t = f64::from(i) / f64::from(STEPS);
            self.mouse_move(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)?;
            self.pump(12)?;
        }
        self.mouse_up(x1, y1)
    }

    /// Pointer-drag the element's center by `(dx, dy)` CSS pixels (sliders).
    pub fn drag_by(&mut self, selector: &str, dx: f64, dy: f64) -> Result<()> {
        let (x0, y0) = self.rect(selector)?.center();
        self.pointer_drag(x0, y0, x0 + dx, y0 + dy)
    }

    /// Move onto `selector`, then drag horizontally by `dx` CSS pixels.
    /// `dx == 0` presses and releases (a sense / checkbox control).
    /// The pointer eases onto the control. If it is not on screen yet, the
    /// pointer wanders briefly so a widget that appears on mouse movement can show.
    pub fn slide(&mut self, selector: impl Into<By>, dx: f64) -> Result<()> {
        let selector = self.resolve(selector.into())?;
        self.present_pointer(&selector)?;
        let (x, y) = self.rect(&selector)?.center();
        self.ease_pointer(x, y)?;
        if dx.abs() < 0.5 {
            self.mouse_down_on(&selector, x, y)?;
            self.pump(52)?;
            return self.mouse_up_on(&selector, x, y);
        }
        self.drag_by(&selector, dx, 0.0)
    }

    fn shown(&mut self, selector: &str) -> bool {
        self.rect(selector)
            .map(|r| r.width > 1.0 && r.height > 1.0)
            .unwrap_or(false)
    }

    fn present_pointer(&mut self, selector: &str) -> Result<()> {
        if self.shown(selector) {
            return Ok(());
        }
        let mut x = 42.0;
        let mut y = 58.0;
        for i in 1..=90 {
            if self.shown(selector) {
                return Ok(());
            }
            let n = i as f64;
            x += 6.0 + (n * 0.61).sin() * 2.2;
            y += 3.0 + (n * 0.47).cos() * 1.6;
            let _ = self.mouse_move(x, y);
            self.pump(16)?;
        }
        if self.shown(selector) {
            Ok(())
        } else {
            Err(Error {
                kind: ErrorKind::NotFound,
                message: format!("selector not visible: {selector}"),
            })
        }
    }

    fn ease_pointer(&mut self, tx: f64, ty: f64) -> Result<()> {
        let mut x = (tx - 80.0).max(8.0);
        let mut y = (ty - 36.0).max(8.0);
        for i in 1..=12 {
            let n = i as f64;
            x += 9.0 + (n * 0.7).sin() * 2.4;
            y += 4.0 + (n * 0.5).cos() * 1.8;
            self.mouse_move(x, y)?;
            self.pump(18)?;
        }
        for i in 1..=22 {
            let t = i as f64 / 22.0;
            let e = t * t * (3.0 - 2.0 * t);
            self.mouse_move(
                x + (tx - x) * e + (i as f64).sin() * 1.5,
                y + (ty - y) * e + (i as f64 * 0.8).cos() * 1.2,
            )?;
            self.pump(16)?;
        }
        self.mouse_move(tx, ty)
    }

    /// Pointer-drag `from` onto the center of `to` (sortables / drop targets).
    pub fn drag_onto(&mut self, from: &str, to: &str) -> Result<()> {
        let (x0, y0) = self.rect(from)?.center();
        let (x1, y1) = self.rect(to)?.center();
        self.pointer_drag(x0, y0, x1, y1)
    }

    /// Trusted pointer+mouse move (`isTrusted === true`).
    pub fn mouse_move(&mut self, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe { sys::lp_mouse_event(self.raw, 0, x, y) })
    }

    /// Trusted left-button press.
    pub fn mouse_down(&mut self, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe { sys::lp_mouse_event(self.raw, 1, x, y) })
    }

    /// Trusted left-button release + click.
    pub fn mouse_up(&mut self, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe { sys::lp_mouse_event(self.raw, 2, x, y) })
    }

    pub fn mouse_move_on(&mut self, selector: &str, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe {
            sys::lp_mouse_selector(self.raw, 0, x, y, selector.as_ptr(), selector.len())
        })
    }

    pub fn mouse_down_on(&mut self, selector: &str, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe {
            sys::lp_mouse_selector(self.raw, 1, x, y, selector.as_ptr(), selector.len())
        })
    }

    pub fn mouse_up_on(&mut self, selector: &str, x: f64, y: f64) -> Result<()> {
        self.ok(unsafe {
            sys::lp_mouse_selector(self.raw, 2, x, y, selector.as_ptr(), selector.len())
        })
    }

    /// Pump timers, network and script for about `ms` milliseconds.
    /// Also runs jsrpc actions that were registered on this page.
    pub fn pump(&mut self, ms: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_pump(self.raw, ms) })?;
        #[cfg(feature = "jsrpc")]
        self.drain_jsrpc()?;
        Ok(())
    }

    /// Listen for jsrpc calls over HTTP and WebSocket.
    #[cfg(feature = "jsrpc")]
    pub fn serve_jsrpc(&mut self, addr: &str) -> Result<JsRpc> {
        let rpc = JsRpc::bind(addr)?;
        let handle = rpc.clone();
        self.jsrpc = Some(rpc);
        Ok(handle)
    }

    /// Listen for jsrpc calls over HTTPS and WSS. The certificate is PEM text.
    #[cfg(feature = "jsrpc")]
    pub fn serve_jsrpc_tls(&mut self, addr: &str, cert_pem: &str, key_pem: &str) -> Result<JsRpc> {
        let rpc = JsRpc::bind_tls(addr, cert_pem, key_pem)?;
        let handle = rpc.clone();
        self.jsrpc = Some(rpc);
        Ok(handle)
    }

    /// Register `function_js` (a JavaScript function expression) as a jsrpc action.
    /// It runs on the next [`Browser::pump`].
    #[cfg(feature = "jsrpc")]
    pub fn jsrpc_action(&mut self, group: &str, action: &str, function_js: &str) -> Result<()> {
        let rpc = self.jsrpc.clone().ok_or_else(|| Error {
            kind: ErrorKind::Invalid,
            message: "jsrpc server is not running".into(),
        })?;
        if function_js.trim().is_empty() {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: "jsrpc function is empty".into(),
            });
        }
        let script = jsrpc::define_action_script(group, action, function_js);
        self.eval_value(&script)?;
        rpc.page_action(group, action);
        Ok(())
    }

    #[cfg(feature = "jsrpc")]
    fn drain_jsrpc(&mut self) -> Result<()> {
        let Some(rpc) = self.jsrpc.clone() else {
            return Ok(());
        };
        while let Some(job) = rpc.poll_page() {
            let script = jsrpc::run_action_script(&job.group, &job.action, &job.param);
            let result = match self.eval_value(&script) {
                Ok(value) => jsrpc::page_result(&value),
                Err(err) => Err(err.message),
            };
            job.finish(result);
        }
        Ok(())
    }

    /// Images / iframes / workers / stylesheets. Scripts still run when these are off.
    pub fn set_resources(&mut self, resources: Resources) -> Result<()> {
        self.ok(unsafe {
            sys::lp_set_load_resources(
                self.raw,
                resources.image as c_int,
                resources.iframe as c_int,
                resources.worker as c_int,
                resources.stylesheet as c_int,
            )
        })
    }

    /// Drop detached JS (XHR wrappers, eval strings) so pinned native arenas
    /// can return to the pool. Call after a large in-page XHR / `eval`.
    pub fn gc(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_gc(self.raw) })
    }

    /// Run an already-fetched HTML body at `res.url`'s origin. The document
    /// stays so you can `eval` / `document.cookie` / `page.req` on the same
    /// jar. Call [`Browser::drop_page`] to throw the page away.
    pub fn play(&mut self, res: &crate::HttpResponse) -> Result<crate::Play> {
        crate::protocol::play(self, res, PlayOpts::default())
    }

    pub fn play_with(&mut self, res: &crate::HttpResponse, opts: PlayOpts) -> Result<crate::Play> {
        crate::protocol::play(self, res, opts)
    }

    pub fn play_html(&mut self, url: &str, html: &str) -> Result<crate::Play> {
        crate::protocol::play_html(self, url, html, 200, PlayOpts::default())
    }

    pub fn play_html_with(&mut self, url: &str, html: &str, opts: PlayOpts) -> Result<crate::Play> {
        crate::protocol::play_html(self, url, html, 200, opts)
    }

    /// Run a local script as the only code of a document at `url`.
    /// Pass arguments afterwards with [`Browser::construct`], as Rust values.
    pub fn play_script(
        &mut self,
        url: &str,
        javascript: &str,
        opts: PlayOpts,
    ) -> Result<crate::Play> {
        let mut html = String::with_capacity(javascript.len() + 80);
        html.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><script>");
        html.push_str(javascript);
        html.push_str("</script></head><body></body></html>");
        self.play_html_with(url, &html, opts)
    }

    /// Run fetched HTML until `until`'s cookie or global function appears.
    /// Stylesheets, images, iframes and workers stay off. The default releases
    /// the document and keeps the cookie jar.
    pub fn play_until(
        &mut self,
        res: &crate::HttpResponse,
        until: PlayUntil,
    ) -> Result<crate::Play> {
        crate::protocol::play_until(self, res, &until)
    }

    pub fn play_html_until(
        &mut self,
        url: &str,
        html: &str,
        until: PlayUntil,
    ) -> Result<crate::Play> {
        crate::protocol::play_html_until(self, url, html, 200, &until)
    }

    /// `about:blank` + `gc`. Cookie jar stays.
    pub fn drop_page(&mut self) -> Result<()> {
        crate::protocol::drop_page(self)
    }

    pub fn heap_stats(&mut self) -> Result<HeapStats> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_heap_stats(self.raw, &mut buf) })?;
        Ok(HeapStats::from_json(&take_buf(buf)))
    }

    pub fn eval(&mut self, script: &str) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_eval(self.raw, script.as_ptr(), script.len(), &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// Always JSON (`null` for `undefined`). Awaits a returned Promise.
    pub fn eval_json(&mut self, script: &str) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_eval_json(self.raw, script.as_ptr(), script.len(), &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn html(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_html(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn url(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_url(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// Engine-committed URL is `about:blank` / `data:` / empty.
    /// [`Patch::site`] does not change this.
    pub fn is_blank(&mut self) -> bool {
        crate::is_blank_url(&self.url().unwrap_or_default())
    }

    /// Engine document is a real http(s) page on `site`'s host.
    pub fn origin_ready(&mut self, site: &str) -> bool {
        crate::origin_matches(&self.url().unwrap_or_default(), site)
    }

    /// Navigate to `site` when the committed URL is still blank or another host.
    pub fn ensure_origin(&mut self, site: &str) -> Result<bool> {
        self.ensure_origin_with(
            site,
            GotoOptions {
                timeout_ms: 18_000,
                wait_until: WaitUntil::DomContentLoaded,
            },
        )
    }

    pub fn ensure_origin_with(&mut self, site: &str, opts: GotoOptions) -> Result<bool> {
        if self.origin_ready(site) {
            return Ok(true);
        }
        if self.page_count() == 0 {
            let _ = self.new_page();
        }
        let _ = self.open_with(site, opts);
        Ok(self.origin_ready(site))
    }

    /// Same ready-check as [`ensure_origin`], but [`play_html`] at `site`
    /// instead of fetching the live page. Empty `html` is [`ORIGIN_STUB`].
    /// Cookie / XHR / `page.req` follow that host. No SPA.
    pub fn ensure_origin_html(&mut self, site: &str, html: &str) -> Result<bool> {
        crate::protocol::ensure_origin_html(self, site, html)
    }

    /// Cookie as the current document sees it (`document.cookie`, then jar).
    pub fn document_cookie(&mut self, name: &str) -> Result<Option<String>> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 128
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Ok(None);
        }
        let n = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
        let js = format!(
            "(function(){{try{{var n={n};var parts=String(document.cookie||'').split(';');for(var i=0;i<parts.length;i++){{var p=parts[i].trim();var eq=p.indexOf('=');if(eq<1)continue;if(p.slice(0,eq)===n)return p.slice(eq+1);}}return '';}}catch(e){{return '';}}}})()"
        );
        if let Ok(raw) = self.eval(&js) {
            let v = raw.trim().trim_matches('"').to_string();
            if !v.is_empty() && v != "undefined" && v != "null" {
                return Ok(Some(v));
            }
        }
        self.cookie(name)
    }

    /// Another tab. There is no page cap. Close it with [`Self::close_page`]
    /// or [`Self::tab`] when the value is in hand, and [`Self::quit`] when the
    /// browser itself is done. Both free the native heap before they return.
    pub fn new_page(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_new_page(self.raw) })
    }

    pub fn page_count(&self) -> u32 {
        unsafe { sys::lp_page_count(self.raw) as u32 }
    }

    pub fn set_page(&mut self, index: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_set_page(self.raw, index) })
    }

    pub(crate) fn focus_page_id(&mut self, id: u32) -> Result<()> {
        let list = self.page_list()?;
        let idx = list
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.index)
            .ok_or_else(|| Error {
                kind: ErrorKind::NoPage,
                message: format!("tab page id {id} is gone"),
            })?;
        self.set_page(idx)
    }

    /// Close the current tab and return its arenas to the OS before this returns.
    pub fn close_page(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_close_page(self.raw) })
    }

    /// Close every tab. Nothing is left for a later call to inherit.
    pub fn close_tabs(&mut self) -> Result<()> {
        let mut spins = 0u32;
        while self.page_count() > 0 {
            spins += 1;
            if spins > 10_000 {
                return Err(Error {
                    kind: ErrorKind::Internal,
                    message: "close_tabs made no progress".into(),
                });
            }
            self.close_page()?;
        }
        self.gc()
    }

    /// Open a tab, run `body`, then close that tab whether `body` succeeds or not.
    pub fn tab<T>(&mut self, body: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.new_page()?;
        let out = body(self);
        let _ = self.close_page();
        out
    }

    /// Close every tab and free this engine. Drop does the same free;
    /// `quit` is the name to call when a long-running process is finished
    /// with this browser.
    pub fn quit(mut self) -> Result<()> {
        let closed = self.close_tabs();
        drop(self);
        closed
    }

    pub fn pages(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_pages(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn frames(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_frames(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// `0` returns to the current page's main frame.
    pub fn set_frame(&mut self, frame_id: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_set_frame(self.raw, frame_id) })
    }

    pub fn frame_selector(&mut self, selector: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_frame_selector(self.raw, selector.as_ptr(), selector.len()) })
    }

    pub fn observe_requests(&mut self, on: bool) -> Result<()> {
        self.ok(unsafe { sys::lp_observe_requests(self.raw, if on { 1 } else { 0 }) })
    }

    pub fn requests(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_requests(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// One observed (or hook-hit) request: xhr/fetch include headers and bodies.
    pub fn request(&mut self, id: u32) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_request(self.raw, id, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn clear_requests(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_clear_requests(self.raw) })
    }

    /// JSON array of `<img>`, `<canvas>` and CSS background images on the page.
    pub fn images(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_images(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// First-response bytes for `selector` (`<img>` / cached background), or a
    /// PNG of a canvas that JS has drawn into.
    pub fn image_bytes(&mut self, selector: &str) -> Result<Vec<u8>> {
        let mut buf = LpBuf::default();
        self.ok(unsafe {
            sys::lp_image_bytes(self.raw, selector.as_ptr(), selector.len(), &mut buf)
        })?;
        Ok(take_bytes(buf))
    }

    /// JSON array of `<video>`, `<audio>` and `<source>` on the page.
    pub fn medias(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_medias(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// Bytes already buffered on the media element (or its URL cache).
    /// This is not the 8MB dump prefix.
    pub fn media_bytes(&mut self, selector: &str) -> Result<Vec<u8>> {
        let mut buf = LpBuf::default();
        self.ok(unsafe {
            sys::lp_media_bytes(self.raw, selector.as_ptr(), selector.len(), &mut buf)
        })?;
        Ok(take_bytes(buf))
    }

    /// Download the complete file from `src` (up to 512MB). Does not change dump.
    pub fn media_file(&mut self, selector: &str) -> Result<Vec<u8>> {
        let mut buf = LpBuf::default();
        self.ok(unsafe {
            sys::lp_media_file(self.raw, selector.as_ptr(), selector.len(), &mut buf)
        })?;
        Ok(take_bytes(buf))
    }

    /// GET `url` with this session's cookies, extra headers and Referer.
    /// Does not go through `eval`. Default cap 64MB.
    pub fn fetch_bytes(&mut self, url: &str) -> Result<Vec<u8>> {
        self.fetch_bytes_with(url, FetchOptions::default())
    }

    pub fn fetch_bytes_with(&mut self, url: &str, opts: FetchOptions) -> Result<Vec<u8>> {
        let mut buf = LpBuf::default();
        self.ok(unsafe {
            sys::lp_fetch(
                self.raw,
                url.as_ptr(),
                url.len(),
                opts.timeout_ms,
                opts.max_bytes,
                &mut buf,
            )
        })?;
        Ok(take_bytes(buf))
    }

    /// Fetch `url` (session cookies / Referer) and write it to `path`. Cap 512MB.
    pub fn download(&mut self, url: &str, path: impl AsRef<Path>) -> Result<()> {
        self.download_with(url, path, FetchOptions::default())
    }

    pub fn download_with(
        &mut self,
        url: &str,
        path: impl AsRef<Path>,
        opts: FetchOptions,
    ) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        self.ok(unsafe {
            sys::lp_download(
                self.raw,
                url.as_ptr(),
                url.len(),
                path.as_ptr(),
                path.len(),
                opts.timeout_ms,
            )
        })
    }

    /// Fetch several URLs into `dir` as `000`, `001`, … Returns written paths.
    pub fn download_urls(
        &mut self,
        urls: &[&str],
        dir: impl AsRef<Path>,
    ) -> Result<Vec<std::path::PathBuf>> {
        let dir = dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        let mut out = Vec::with_capacity(urls.len());
        for (i, url) in urls.iter().enumerate() {
            let path = dir.join(format!("{i:03}"));
            self.download(url, &path)?;
            out.push(path);
        }
        Ok(out)
    }

    /// PNG of one element (empty clip) or a rectangle of already-loaded images.
    pub fn capture(&mut self, selector: Option<&str>, clip: Option<Clip>) -> Result<Vec<u8>> {
        let (ptr, len) = match selector {
            Some(s) => (s.as_ptr(), s.len()),
            None => (std::ptr::null(), 0),
        };
        let c = clip.unwrap_or_default();
        let mut buf = LpBuf::default();
        self.ok(unsafe {
            sys::lp_capture(self.raw, ptr, len, c.x, c.y, c.width, c.height, &mut buf)
        })?;
        Ok(take_bytes(buf))
    }

    /// Add an XHR/fetch hook. JSON:
    /// `{url, action: listen|modify|fulfill|pause|abort, match?, flags?,
    /// resource?, method?, setUrl?, setMethod?, setHeaders?, addHeaders?,
    /// setBody?, status?, headers?, body?}`.
    /// `match` is `glob` (default: `*` any run, `?` one char), `regex`
    /// (JS-style; unanchored unless `^`), or `exact` (`?` is literal).
    /// `/pattern/i` is treated as regex. Default `resource` is `xhr,fetch`.
    pub fn add_hook(&mut self, json: &str) -> Result<u32> {
        let mut id = 0u32;
        self.ok(unsafe { sys::lp_hook_add(self.raw, json.as_ptr(), json.len(), &mut id) })?;
        Ok(id)
    }

    pub fn hooks(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_hooks(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn clear_hooks(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_hook_clear(self.raw) })
    }

    /// Paused requests (action `pause`) as JSON.
    pub fn pending_requests(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_hook_pending(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    /// Requests that matched a hook (listen/modify/fulfill/pause/abort).
    pub fn hook_hits(&mut self) -> Result<String> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_hook_hits(self.raw, &mut buf) })?;
        Ok(take_buf(buf))
    }

    pub fn continue_request(&mut self, id: u32, modify_json: Option<&str>) -> Result<()> {
        let (ptr, len) = match modify_json {
            Some(s) => (s.as_ptr(), s.len()),
            None => (std::ptr::null(), 0),
        };
        self.ok(unsafe { sys::lp_hook_continue(self.raw, id, ptr, len) })
    }

    /// `json` is `{status?, headers?, body?}`.
    pub fn fulfill_request(&mut self, id: u32, json: &str) -> Result<()> {
        self.ok(unsafe { sys::lp_hook_fulfill(self.raw, id, json.as_ptr(), json.len()) })
    }

    pub fn fail_request(&mut self, id: u32) -> Result<()> {
        self.ok(unsafe { sys::lp_hook_fail(self.raw, id) })
    }

    pub fn hook(&mut self, url: impl Into<String>) -> HookBuilder<'_> {
        HookBuilder {
            browser: self,
            hook: Hook::new(url),
        }
    }

    pub fn add(&mut self, hook: &Hook) -> Result<u32> {
        self.add_hook(&hook.to_json())
    }

    pub fn hook_list(&mut self) -> Result<Vec<HookRule>> {
        net::parse_json(&self.hooks()?, "hooks")
    }

    pub fn pending(&mut self) -> Result<Vec<PendingRequest>> {
        net::parse_json(&self.pending_requests()?, "pending")
    }

    pub fn hits(&mut self) -> Result<Vec<HookHit>> {
        net::parse_json(&self.hook_hits()?, "hits")
    }

    pub fn wait_pending(&mut self, timeout_ms: u32) -> Result<PendingRequest> {
        self.wait_pending_match(|_| true, timeout_ms)
    }

    pub fn wait_pending_url(&mut self, needle: &str, timeout_ms: u32) -> Result<PendingRequest> {
        self.wait_pending_match(|r| r.url.contains(needle), timeout_ms)
    }

    fn wait_pending_match(
        &mut self,
        pred: impl Fn(&PendingRequest) -> bool,
        timeout_ms: u32,
    ) -> Result<PendingRequest> {
        let budget = if timeout_ms == 0 { 10_000 } else { timeout_ms };
        let start = Instant::now();
        loop {
            if let Some(hit) = self.pending()?.into_iter().find(&pred) {
                return Ok(hit);
            }
            if start.elapsed().as_millis() as u32 >= budget {
                return Err(Error {
                    kind: ErrorKind::Timeout,
                    message: "no pending request".into(),
                });
            }
            self.pump(150)?;
        }
    }

    pub fn resume(&mut self, id: u32) -> ResumeBuilder<'_> {
        ResumeBuilder {
            browser: self,
            id,
            patch: Modify::new(),
        }
    }

    pub fn reply(&mut self, id: u32) -> ReplyBuilder<'_> {
        ReplyBuilder {
            browser: self,
            id,
            status: 200,
            headers: Default::default(),
            body: None,
        }
    }

    pub fn list_requests(&mut self) -> Result<Vec<HttpRecord>> {
        net::parse_json(&self.requests()?, "requests")
    }

    pub fn get_request(&mut self, id: u32) -> Result<HttpRecord> {
        net::parse_json(&self.request(id)?, "request")
    }

    pub fn cookie_list(&mut self) -> Result<Vec<Cookie>> {
        net::parse_json(&self.cookies()?, "cookies")
    }

    pub fn cookie(&mut self, name: &str) -> Result<Option<String>> {
        Ok(self
            .cookie_list()?
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
            .map(|c| c.value))
    }

    pub fn set_cookie(&mut self, cookie: Cookie) -> Result<()> {
        self.set_cookies(&[cookie])
    }

    /// Replace every cookie for `domain` (and its parent/subdomains), then add.
    /// Other sites in the jar stay. Use this when one long-lived `Browser`
    /// serves the next caller; [`add_cookies`] only appends.
    pub fn replace_cookies(&mut self, domain: &str, cookies: impl CookieInput) -> Result<()> {
        let site = domain.trim();
        if site.is_empty() {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: "cookie domain is empty".into(),
            });
        }
        let incoming = cookies.to_cookies().map_err(|message| Error {
            kind: ErrorKind::Invalid,
            message,
        })?;
        let kept: Vec<Cookie> = self
            .cookie_list()?
            .into_iter()
            .filter(|c| match c.domain.as_deref() {
                Some(d) => !crate::cookie::domain_covers(site, d),
                None => true,
            })
            .collect();
        self.clear_cookies()?;
        if !kept.is_empty() {
            self.set_cookies(&kept)?;
        }
        self.add_cookies(site, incoming)
    }

    /// Header string, `json!({...})`, or `cookies!({...})`.
    pub fn add_cookies(&mut self, domain: &str, cookies: impl CookieInput) -> Result<()> {
        let extra = cookies.to_cookies().map_err(|message| Error {
            kind: ErrorKind::Invalid,
            message,
        })?;
        let extra: Vec<Cookie> = extra
            .into_iter()
            .map(|c| {
                if c.domain.is_none() {
                    c.for_site(domain)
                } else {
                    c
                }
            })
            .collect();
        self.set_cookies(&extra)
    }

    pub fn set_jar(&mut self, cookies: impl CookieInput) -> Result<()> {
        let list = cookies.to_cookies().map_err(|message| Error {
            kind: ErrorKind::Invalid,
            message,
        })?;
        self.set_cookies(&list)
    }

    /// JSON array, Netscape `cookies.txt`, or `name=value; …` (no domain).
    pub fn load_cookies(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let raw = std::fs::read_to_string(path).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        let cookies = Cookie::parse(&raw).map_err(|message| Error {
            kind: ErrorKind::Invalid,
            message,
        })?;
        self.set_cookies(&cookies)
    }

    pub fn set_cookies(&mut self, cookies: &[Cookie]) -> Result<()> {
        let json = serde_json::to_string(cookies).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("cookies json: {err}"),
        })?;
        self.ok(unsafe { sys::lp_set_cookies(self.raw, json.as_ptr(), json.len()) })
    }

    pub fn page_list(&mut self) -> Result<Vec<PageInfo>> {
        net::parse_json(&self.pages()?, "pages")
    }

    pub fn frame_list(&mut self) -> Result<Vec<FrameInfo>> {
        net::parse_json(&self.frames()?, "frames")
    }

    pub fn image_list(&mut self) -> Result<Vec<ImageInfo>> {
        net::parse_json(&self.images()?, "images")
    }

    pub fn media_list(&mut self) -> Result<Vec<MediaInfo>> {
        net::parse_json(&self.medias()?, "medias")
    }

    pub fn title(&mut self) -> Result<String> {
        match self.eval_value("document.title")? {
            serde_json::Value::String(s) => Ok(s),
            other => Ok(other.to_string()),
        }
    }

    pub fn eval_value(&mut self, script: &str) -> Result<serde_json::Value> {
        let raw = self.eval_json(script)?;
        serde_json::from_str(&raw).map_err(|err| Error {
            kind: ErrorKind::Eval,
            message: format!("eval_value: {err}; json={raw}"),
        })
    }

    /// Run `function main(arg)` from a [`Script`] file.
    pub fn eval_script(
        &mut self,
        script: &crate::Script,
        arg: &impl serde::Serialize,
    ) -> Result<serde_json::Value> {
        self.eval_value(&script.program(arg)?)
    }

    /// `new window.<ctor>(options).<method>(arg)`. Awaits a Promise.
    /// `options` and `arg` are Rust values (`Serialize`). Field names the script
    /// expects are kept with `serde(rename)`.
    /// `hooks` are empty functions merged into `options`, because JSON cannot hold functions.
    /// `ctor` is a dotted identifier chain. `method` and each hook are single identifiers.
    pub fn construct(
        &mut self,
        ctor: &str,
        method: &str,
        options: &impl serde::Serialize,
        arg: &impl serde::Serialize,
        hooks: &[&str],
    ) -> Result<serde_json::Value> {
        let options = serde_json::to_value(options).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("construct options: {err}"),
        })?;
        let arg = serde_json::to_value(arg).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("construct arg: {err}"),
        })?;
        let script = protocol::construct_script(ctor, method, &options, &arg, hooks)?;
        self.eval_value(&script)
    }

    /// Run a [`Call`]. The page function is unchanged; the script is generated
    /// from the typed options, callbacks and URL watch.
    pub fn install(&mut self, call: &crate::Call) -> Result<serde_json::Value> {
        self.eval_value(&call.script()?)
    }

    /// String stored by a [`Call`] callback or [`XhrWatch`].
    pub fn slot(&mut self, name: &str) -> Result<String> {
        let value = self.eval_value(&crate::call::slot_script(name)?)?;
        Ok(value.as_str().unwrap_or("").to_string())
    }

    /// Set each slot to an empty string.
    pub fn clear_slots(&mut self, names: &[&str]) -> Result<()> {
        self.eval_value(&crate::call::clear_slots_script(names)?)?;
        Ok(())
    }

    /// Call `method` on the object returned by the last [`Browser::install`].
    pub fn invoke(&mut self, method: &str) -> Result<bool> {
        Ok(self
            .eval_value(&crate::call::invoke_script(method)?)?
            .as_bool()
            .unwrap_or(false))
    }

    /// `window.<func>(arg, obj => ...)`. `arg` is a Rust value. The method names
    /// in `cb` are identifiers on the object the function passes back.
    /// [`Browser::callback_value`] reads what `cb.read` returned after success.
    pub fn callback(
        &mut self,
        func: &str,
        arg: &impl serde::Serialize,
        cb: &Callback,
    ) -> Result<serde_json::Value> {
        let arg = serde_json::to_value(arg).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("callback arg: {err}"),
        })?;
        let script = protocol::callback_script(func, &arg, cb)?;
        self.eval_value(&script)
    }

    /// Value saved by [`Browser::callback`] after the success method runs.
    pub fn callback_value(&mut self) -> Result<serde_json::Value> {
        self.eval_value("return window.__wispVal==null?null:window.__wispVal")
    }

    /// Call one method on the object [`Browser::callback`] received.
    pub fn callback_call(&mut self, method: &str) -> Result<bool> {
        let script = protocol::callback_reset_script(method)?;
        Ok(self.eval_value(&script)?.as_bool().unwrap_or(false))
    }

    /// Enumerable names on `window`.
    pub fn window_keys(&mut self) -> Result<Vec<String>> {
        let value = self.eval_value("return Object.keys(window)")?;
        Ok(value
            .as_array()
            .map(|keys| {
                keys.iter()
                    .filter_map(|key| key.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        self.mouse_move(x, y)?;
        self.mouse_down(x, y)?;
        self.mouse_up(x, y)
    }

    /// Trusted clicks at viewport points. The pointer travels on a short curve,
    /// then presses. Nothing is rasterized: callers pass coordinates, not a picture.
    pub fn human_click(&mut self, points: &[(f64, f64)]) -> Result<()> {
        if points.is_empty() {
            return Ok(());
        }
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
            | 1;
        let mut unit = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let first = points[0];
        let mut cur = (first.0 + (unit() - 0.5) * 36.0, (first.1 - 28.0).max(2.0));
        for &(tx, ty) in points {
            let dist = ((tx - cur.0).powi(2) + (ty - cur.1).powi(2)).sqrt();
            let n = ((dist / 8.0) as usize).clamp(8, 18);
            let (mx, my) = ((cur.0 + tx) / 2.0, (cur.1 + ty) / 2.0);
            let (px, py) = (-(ty - cur.1), tx - cur.0);
            let plen = (px * px + py * py).sqrt().max(1.0);
            let bow = (unit() - 0.5) * dist * 0.16;
            let (cx, cy) = (mx + px / plen * bow, my + py / plen * bow);
            for i in 1..=n {
                let t = i as f64 / n as f64;
                let s = 10.0 * t.powi(3) - 15.0 * t.powi(4) + 6.0 * t.powi(5);
                let u = 1.0 - s;
                self.mouse_move(
                    u * u * cur.0 + 2.0 * u * s * cx + s * s * tx,
                    u * u * cur.1 + 2.0 * u * s * cy + s * s * ty,
                )?;
                self.pump(8)?;
            }
            self.mouse_move(tx, ty)?;
            self.mouse_down(tx, ty)?;
            self.pump(48)?;
            self.mouse_up(tx, ty)?;
            self.pump(520)?;
            cur = (tx, ty);
        }
        Ok(())
    }

    pub fn screenshot(&mut self, selector: &str) -> Result<Vec<u8>> {
        self.capture(Some(selector), None)
    }

    /// Element bytes (`<img>` cache) or a PNG screenshot. Writes `path`.
    pub fn save_image(&mut self, selector: &str, path: impl AsRef<Path>) -> Result<()> {
        let bytes = match self.image_bytes(selector) {
            Ok(b) if !b.is_empty() => b,
            _ => self.screenshot(selector)?,
        };
        std::fs::write(path, bytes).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })
    }

    pub fn screenshot_clip(&mut self, clip: Clip) -> Result<Vec<u8>> {
        self.capture(None, Some(clip))
    }

    pub fn set_headers<I, K, V>(&mut self, headers: I) -> Result<()>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (name, value) in headers {
            self.set_extra_header(&name.into(), &value.into())?;
        }
        Ok(())
    }

    pub fn storage_map(
        &mut self,
        kind: StorageKind,
    ) -> Result<std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>>
    {
        net::origin_storage(&self.storage(kind)?)
    }

    pub fn local_storage(&mut self) -> Result<serde_json::Value> {
        serde_json::from_str(&self.storage(StorageKind::Local)?).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: format!("localStorage json: {err}"),
        })
    }

    pub fn session_storage(&mut self) -> Result<serde_json::Value> {
        serde_json::from_str(&self.storage(StorageKind::Session)?).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: format!("sessionStorage json: {err}"),
        })
    }

    pub fn set_local_storage(&mut self, json: &str) -> Result<()> {
        self.set_storage_json(StorageKind::Local, json)
    }

    pub fn set_session_storage(&mut self, json: &str) -> Result<()> {
        self.set_storage_json(StorageKind::Session, json)
    }

    /// Status of the last [`Self::open`]. Protocol responses use [`Self::get`].
    pub fn last_nav(&mut self) -> Result<Nav> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_nav(self.raw, &mut buf) })?;
        net::parse_json(&take_buf(buf), "nav")
    }

    /// Reclassify the current document after application-specific waits.
    pub fn page_result(&mut self) -> Result<PageResult> {
        self.last_nav()?.page_result.ok_or_else(|| Error {
            kind: ErrorKind::Internal,
            message: "page_result requires a current browser engine".into(),
        })
    }

    /// Classify a navigation without inspecting stale content after a failed load.
    pub fn open_result(&mut self, url: &str) -> Result<PageResult> {
        match self.open(url) {
            Ok(()) => self.page_result(),
            Err(e) => match e.kind {
                ErrorKind::Navigate | ErrorKind::Timeout => Ok(PageResult::NetworkError),
                ErrorKind::Eval => Ok(PageResult::RenderError),
                _ => Err(e),
            },
        }
    }

    pub fn resolve(&mut self, q: impl Into<By>) -> Result<String> {
        locate::resolve(self, &q.into())
    }

    pub fn ele(&mut self, q: impl Into<By>) -> Result<Elem> {
        Ok(Elem {
            sel: self.resolve(q)?,
        })
    }

    pub fn ele_rel(&mut self, from: &str, kind: Rel, q: Option<By>) -> Result<Elem> {
        let q = q.map(|b| match b {
            By::Css(s) => json!({"k":"css","v":s}),
            By::Text(t) => json!({"k":"text","v":t}),
            By::Attr(n, v) => json!({"k":"attr","n":n,"v":v}),
            By::Placeholder(t) => json!({"k":"ph","v":t}),
            By::Field(f) => json!({"k":"field","v":f.as_str()}),
            By::XPath(x) => json!({"k":"xpath","v":x}),
            By::Role { role, name } => json!({"k":"role","role":role,"name":name}),
            By::Rel { .. } => json!({"k":"css","v":"*"}),
        });
        self.ele(By::Rel {
            from: from.to_string(),
            kind,
            q: q.map(|v| v.to_string()),
        })
    }

    pub fn eval_text(&mut self, selector: &str) -> Result<String> {
        let sel = serde_json::to_string(selector).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: err.to_string(),
        })?;
        match self.eval_value(&format!(
            "(function(){{var e=document.querySelector({sel});return e?(e.innerText||e.textContent||''):null;}})()"
        ))? {
            serde_json::Value::String(s) => Ok(s.trim().to_string()),
            serde_json::Value::Null => Err(Error {
                kind: ErrorKind::NotFound,
                message: format!("selector not found: {selector}"),
            }),
            other => Ok(other.to_string()),
        }
    }

    pub fn wait_visible(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("visible", &sel), timeout_ms)
    }

    pub fn wait_clickable(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("clickable", &sel), timeout_ms)
    }

    pub fn wait_hidden(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("hidden", &sel), timeout_ms)
    }

    pub fn wait_gone(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("gone", &sel), timeout_ms)
    }

    pub fn wait_stable(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("stable", &sel), timeout_ms)
    }

    pub fn wait_files(&mut self, q: impl Into<By>, timeout_ms: u32) -> Result<()> {
        let sel = self.resolve(q)?;
        self.wait_script(&locate::wait_script("files", &sel), timeout_ms)
    }

    pub fn wait_title(&mut self, needle: &str, timeout_ms: u32) -> Result<()> {
        let n = serde_json::to_string(needle).unwrap_or_else(|_| "\"\"".into());
        self.wait_script(&format!("document.title.indexOf({n})>=0"), timeout_ms)
    }

    pub fn wait_url(&mut self, needle: &str, timeout_ms: u32) -> Result<()> {
        let n = serde_json::to_string(needle).unwrap_or_else(|_| "\"\"".into());
        self.wait_script(&format!("location.href.indexOf({n})>=0"), timeout_ms)
    }

    pub fn wait_tab(&mut self, count: u32, timeout_ms: u32) -> Result<()> {
        let budget = if timeout_ms == 0 { 10_000 } else { timeout_ms };
        let start = Instant::now();
        loop {
            if self.page_count() >= count {
                return Ok(());
            }
            if start.elapsed().as_millis() as u32 >= budget {
                return Err(Error {
                    kind: ErrorKind::Timeout,
                    message: format!("wait_tab {count}"),
                });
            }
            self.pump(150)?;
        }
    }

    /// 0 overwrite, 1 unique (`file (1).bin`), 2 store as guid.
    pub fn set_download_dir(&mut self, dir: impl AsRef<Path>, rename: Rename) -> Result<()> {
        let dir = dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        let path = dir.to_string_lossy();
        let mode = match rename {
            Rename::Overwrite => 0,
            Rename::Unique => 1,
            Rename::Guid => 2,
        };
        self.ok(unsafe { sys::lp_set_download(self.raw, path.as_ptr(), path.len(), mode) })
    }

    pub fn downloads(&mut self) -> Result<Vec<DownloadTask>> {
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_downloads(self.raw, &mut buf) })?;
        net::parse_json(&take_buf(buf), "downloads")
    }

    pub fn wait_download(&mut self, timeout_ms: u32) -> Result<DownloadTask> {
        let budget = if timeout_ms == 0 { 30_000 } else { timeout_ms };
        let start = Instant::now();
        loop {
            if let Some(d) = self.downloads()?.into_iter().rev().find(|d| d.done()) {
                return Ok(d);
            }
            if start.elapsed().as_millis() as u32 >= budget {
                return Err(Error {
                    kind: ErrorKind::Timeout,
                    message: "no completed download".into(),
                });
            }
            self.pump(150)?;
        }
    }

    /// Click a link; if it is `http(s)` / `data:`, save it. Attachment
    /// navigations are picked up when `set_download_dir` is on.
    pub fn click_download(&mut self, q: impl Into<By>, dest: impl AsRef<Path>) -> Result<PathBuf> {
        let sel = self.resolve(q)?;
        let href = self.eval_value(&format!(
            "(function(){{var e=document.querySelector({sel});if(!e)return null;return e.href||e.getAttribute('href')||e.src||null;}})()",
            sel = serde_json::to_string(&sel).unwrap_or_else(|_| "\"\"".into())
        ))?;
        if let Some(url) = href.as_str() {
            if url.starts_with("http") || url.starts_with("data:") {
                let dest = unique_path(dest.as_ref());
                self.download(url, &dest)?;
                return Ok(dest);
            }
        }
        let before = self.downloads()?.len();
        self.click(&sel)?;
        let budget = 15_000u32;
        let start = Instant::now();
        loop {
            let list = self.downloads()?;
            if list.len() > before {
                if let Some(d) = list
                    .into_iter()
                    .rev()
                    .find(|d| d.done() || d.state == "in_progress")
                {
                    if d.done() {
                        return Ok(PathBuf::from(d.path));
                    }
                }
            }
            if start.elapsed().as_millis() as u32 >= budget {
                return Err(Error {
                    kind: ErrorKind::Timeout,
                    message: "click_download: no file".into(),
                });
            }
            self.pump(150)?;
        }
    }

    pub fn save_url(&mut self, url: &str, path: impl AsRef<Path>, retries: u32) -> Result<PathBuf> {
        let dest = unique_path(path.as_ref());
        let mut last = None;
        for _ in 0..=retries {
            match self.download(url, &dest) {
                Ok(()) => return Ok(dest),
                Err(err) => last = Some(err),
            }
        }
        Err(last.unwrap_or_else(|| Error {
            kind: ErrorKind::Internal,
            message: "save_url failed".into(),
        }))
    }

    pub fn streams(&mut self) -> Result<Vec<StreamEvent>> {
        let _ = self.observe_requests(true);
        let mut buf = LpBuf::default();
        self.ok(unsafe { sys::lp_streams(self.raw, &mut buf) })?;
        net::parse_json(&take_buf(buf), "streams")
    }

    pub fn clear_streams(&mut self) -> Result<()> {
        self.ok(unsafe { sys::lp_clear_streams(self.raw) })
    }

    pub fn wait_ws(&mut self, needle: &str, timeout_ms: u32) -> Result<StreamEvent> {
        self.wait_stream("ws", needle, timeout_ms)
    }

    pub fn wait_sse(&mut self, needle: &str, timeout_ms: u32) -> Result<StreamEvent> {
        self.wait_stream("sse", needle, timeout_ms)
    }

    fn wait_stream(&mut self, kind: &str, needle: &str, timeout_ms: u32) -> Result<StreamEvent> {
        let _ = self.observe_requests(true);
        let budget = if timeout_ms == 0 { 10_000 } else { timeout_ms };
        let start = Instant::now();
        let mut seen = 0usize;
        loop {
            let list = self.streams()?;
            if let Some(ev) = list.into_iter().skip(seen).find(|e| {
                e.kind.eq_ignore_ascii_case(kind)
                    && (needle.is_empty() || e.url.contains(needle) || e.data.contains(needle))
            }) {
                return Ok(ev);
            }
            seen = self.streams()?.len();
            if start.elapsed().as_millis() as u32 >= budget {
                return Err(Error {
                    kind: ErrorKind::Timeout,
                    message: format!("no {kind} event matching {needle}"),
                });
            }
            self.pump(150)?;
        }
    }

    /// New isolated runtime: same fingerprint / UA / proxy / headers, empty jar.
    pub fn context(&mut self) -> Result<Browser> {
        builder_from_session_json(&self.session_json()?).launch()
    }

    pub fn set_proxy_auth(&mut self, proxy: &str, user: &str, pass: &str) -> Result<()> {
        self.set_proxy(Some(&embed_proxy_auth(proxy, user, pass)))
    }

    pub(crate) fn ok(&self, rc: c_int) -> Result<()> {
        if rc == LP_OK {
            return Ok(());
        }
        Err(Error {
            kind: ErrorKind::from_code(rc),
            message: last_error(self.raw),
        })
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            if let Some(dir) = self.user_data.clone() {
                let _ = self.save_session(env::session_file(dir));
            }
            unsafe { sys::lp_runtime_free(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

pub(crate) fn builder_from_session_json(snap: &str) -> BrowserBuilder {
    let v: serde_json::Value = serde_json::from_str(snap).unwrap_or_else(|_| json!({}));
    let mut b = Browser::defaults();
    if let Some(fp) = v.get("fingerprint") {
        let s = if fp.is_string() {
            fp.as_str().unwrap_or("").to_string()
        } else {
            fp.to_string()
        };
        if !s.is_empty() {
            b = b.fingerprint(Fingerprint::json(s));
        }
    }
    if let Some(ua) = v.get("userAgent").and_then(|x| x.as_str()) {
        if !ua.is_empty() {
            b = b.user_agent(ua);
        }
    }
    if let Some(p) = v.get("proxy").and_then(|x| x.as_str()) {
        if !p.is_empty() {
            b = b.proxy(p);
        }
    }
    if let Some(h) = v.get("extraHeaders").and_then(|x| x.as_object()) {
        for (k, val) in h {
            if let Some(s) = val.as_str() {
                b = b.header(k, s);
            }
        }
    }
    b
}

fn embed_proxy_auth(proxy: &str, user: &str, pass: &str) -> String {
    let (scheme, rest) = if let Some(i) = proxy.find("://") {
        (&proxy[..=i + 2], &proxy[i + 3..])
    } else {
        ("", proxy)
    };
    let host = rest.split_once('@').map(|(_, h)| h).unwrap_or(rest);
    format!("{scheme}{}:{}@{host}", pct(user), pct(pass))
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    for i in 1..10_000 {
        let name = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        let p = parent.join(name);
        if !p.exists() {
            return p;
        }
    }
    path.to_path_buf()
}

pub(crate) fn take_buf(buf: LpBuf) -> String {
    String::from_utf8_lossy(&take_bytes(buf)).into_owned()
}

pub(crate) fn take_bytes(buf: LpBuf) -> Vec<u8> {
    if buf.len == 0 || buf.ptr.is_null() {
        return Vec::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(buf.ptr, buf.len) };
    let out = bytes.to_vec();
    unsafe { sys::lp_buf_free(buf) };
    out
}

fn last_error(rt: *mut LpRuntime) -> String {
    let ptr = unsafe { sys::lp_last_error(rt) };
    if ptr.is_null() {
        return "failed to start Lightpanda".into();
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Invalid,
    Fingerprint,
    Navigate,
    Eval,
    Timeout,
    NoPage,
    Internal,
    NotFound,
}

impl ErrorKind {
    fn from_code(rc: c_int) -> Self {
        match rc {
            LP_ERR_INVALID => Self::Invalid,
            LP_ERR_FINGERPRINT => Self::Fingerprint,
            LP_ERR_NAVIGATE => Self::Navigate,
            LP_ERR_EVAL => Self::Eval,
            LP_ERR_TIMEOUT => Self::Timeout,
            LP_ERR_NO_PAGE => Self::NoPage,
            LP_ERR_NOT_FOUND => Self::NotFound,
            LP_ERR_INTERNAL | _ => Self::Internal,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for Error {}

/// `cookies!({ "uid": 3512345678, "SESSDATA": "…", "extra": {"vip":1} })`
#[macro_export]
macro_rules! cookies {
    ($($tt:tt)*) => {
        match $crate::Cookie::from_json(&$crate::json!($($tt)*)) {
            Ok(v) => v,
            Err(err) => panic!("cookies!: {err}"),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "fp-win")]
    #[test]
    fn preset_json() {
        let v: serde_json::Value =
            serde_json::from_str(&Fingerprint::chrome_win().as_json()).unwrap();
        assert_eq!(v["preset"], "chrome-win");
        assert_eq!(v["platform"], "Win32");
        assert_eq!(
            Fingerprint::preset(r#"x"y"#).as_json(),
            r#"{"preset":"x\"y"}"#
        );
    }

    #[test]
    fn protocol_env_is_lean() {
        crate::protocol::apply_env();
        let heap: u32 = std::env::var("LIGHTPANDA_V8_MAX_HEAP_MB")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        assert!(heap > 0 && heap <= 256, "heap={heap}");
        assert_eq!(
            std::env::var("LIGHTPANDA_LOAD_RESOURCES").unwrap_or_default(),
            "none"
        );
        assert_eq!(
            crate::protocol::origin_of("https://a.example/x").as_deref(),
            Some("https://a.example")
        );
    }

    #[test]
    fn resources_default_is_lean() {
        let none = Resources::none();
        assert!(!none.image && !none.iframe && !none.worker && !none.stylesheet);
        let all = Resources::all();
        assert!(all.image && all.iframe && all.worker && all.stylesheet);
        let only = Resources::none().images(true);
        assert!(only.image && !only.worker);
    }

    #[test]
    fn origin_helpers_ignore_patched_blank() {
        assert!(is_blank_url("about:blank"));
        assert!(!origin_matches("about:blank", "https://www.example.com/"));
        assert!(origin_matches(
            "https://www.example.com/path",
            "https://www.example.com/"
        ));
    }

    #[test]
    fn heap_stats_parse() {
        let s = HeapStats::from_json(
            r#"{"used":1,"total":2,"limit":3,"physical":4,"external":5,"malloced":6}"#,
        );
        assert_eq!(s.used, 1);
        assert_eq!(s.limit, 3);
        assert_eq!(s.physical, 4);
    }

    #[test]
    fn wait_until_repr() {
        assert_eq!(WaitUntil::Load as i32, 0);
        assert_eq!(WaitUntil::DomContentLoaded as i32, 1);
        assert_eq!(WaitUntil::Done as i32, 4);
        assert_eq!(StorageKind::Local as i32, 0);
        assert_eq!(StorageKind::Session as i32, 1);
    }

    #[test]
    fn proxy_auth_embeds_userinfo() {
        assert_eq!(
            embed_proxy_auth("http://127.0.0.1:8080", "u", "p@ss"),
            "http://u:p%40ss@127.0.0.1:8080"
        );
        assert_eq!(
            embed_proxy_auth("http://old:x@host:1", "n", "p"),
            "http://n:p@host:1"
        );
        assert_eq!(embed_proxy_auth("host:9", "a", "b"), "a:b@host:9");
    }

    #[test]
    fn unique_path_adds_suffix() {
        let dir = std::env::temp_dir().join(format!("lp-uniq-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("a.bin");
        std::fs::write(&p, b"x").unwrap();
        let u = unique_path(&p);
        assert_ne!(u, p);
        assert!(u.file_name().unwrap().to_string_lossy().contains("a (1)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cookies_macro_numbers() {
        let list = cookies!({
            "uid": 3512345678901_i64,
            "SESSDATA": "xx",
            "extra": { "vip": 1 }
        });
        assert!(list
            .iter()
            .any(|c| c.name == "uid" && c.value == "3512345678901"));
        assert!(list
            .iter()
            .any(|c| c.name == "extra" && c.value.contains("vip")));
    }

    #[test]
    fn skip_native_new_fails_cleanly() {
        if !cfg!(lp_skip_native) {
            return;
        }
        let Err(err) = Browser::new() else {
            panic!("stub runtime must be null");
        };
        assert_eq!(err.kind, ErrorKind::Internal);
        assert!(err.message.contains("SKIP_BUILD"));
    }
}
