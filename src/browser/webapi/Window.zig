// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Francis Bouvier <francis@lightpanda.io>
// Pierre Tachoire <pierre@lightpanda.io>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as
// published by the Free Software Foundation, either version 3 of the
// License, or (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

const std = @import("std");
const lp = @import("lightpanda");

const js = @import("../js/js.zig");
const URL = @import("../URL.zig");
const Frame = @import("../Frame.zig");
const Console = @import("Console.zig");
const History = @import("History.zig");
const Navigation = @import("navigation/Navigation.zig");
const Crypto = @import("Crypto.zig");
const CSS = @import("CSS.zig");
const Navigator = @import("Navigator.zig");
const ModelContext = @import("ModelContext.zig");
const Screen = @import("Screen.zig");
const fingerprint = @import("../fingerprint.zig");
const VisualViewport = @import("VisualViewport.zig");
const Performance = @import("Performance.zig");
const Document = @import("Document.zig");
const Location = @import("Location.zig");
const DOMStringList = @import("collections/DOMStringList.zig");
const Fetch = @import("net/Fetch.zig");
const Event = @import("Event.zig");
const EventTarget = @import("EventTarget.zig");
const ErrorEvent = @import("event/ErrorEvent.zig");
const MessageEvent = @import("event/MessageEvent.zig");
const MessagePort = @import("MessagePort.zig");
const MediaQueryList = @import("css/MediaQueryList.zig");
const storage = @import("storage/storage.zig");
const idb = @import("storage/idb/idb.zig");
const CookieStore = @import("storage/CookieStore.zig");
const CacheStorage = @import("storage/CacheStorage.zig");
const Element = @import("Element.zig");
const CSSStyleProperties = @import("css/CSSStyleProperties.zig");
const CustomElementRegistry = @import("CustomElementRegistry.zig");
const Selection = @import("Selection.zig");
const Timers = @import("Timers.zig");
const Scheduler = @import("Scheduler.zig");
const chrome_env = @import("chrome_env.zig");
const Notification = @import("../../Notification.zig");
const TrustedTypes = @import("trusted_types.zig");

const log = lp.log;

const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{ Window, CrossOriginWindow, CrossOriginLocation, Chrome, ChromeRuntime, ChromeApp, ChromePort, ChromeEvent, External, StyleMedia, SpeechSynthesis, SpeechSynthesisVoice, LaunchQueue, Path2D, AudioTrackList, SourceBuffer, SourceBufferList, TextTrackList, TextTrackCueList, MediaList, DOMRectList, SVGLengthList, SVGNumberList, SpeechSynthesisUtterance, PerformancePaintTiming, MediaEncryptedEvent, BeforeInstallPromptEvent, BarProp };
}

const Window = @This();

pub const Proto = EventTarget;

// Zig's auto layout puts the highest-alignment field at offset 0. An embedded
// Web API object at that address is the same pointer as the Window, so the
// identity map hands the page the window itself (performance === window).
_identity_anchor: u8 align(64) = 0,
_proto: *EventTarget,
_frame: *Frame,
_document: *Document,
_css: CSS = .init,
_crypto: Crypto = .init,
_console: Console = .init,
_navigator: Navigator = .init,
_chrome: ?*Chrome = null,
_trusted_types: TrustedTypes.TrustedTypePolicyFactory = .{},
_external: External = .{},
_style_media: StyleMedia = .{},
_bars: [6]BarProp = .{ .{}, .{}, .{}, .{}, .{}, .{} },
_user_activation_sticky: bool = false,
_user_activation_transient: bool = false,
_speech: SpeechSynthesis = .{},
_model_context: ModelContext = .init,
_screen: *Screen,
_visual_viewport: *VisualViewport,
_performance: Performance,
_cookie_store: ?*CookieStore = null,
_cache_storage: ?*CacheStorage = null,
_idb_factory: ?*idb.IDBFactory = null,
_on_load: ?js.Function.Global = null,
_on_pageshow: ?js.Function.Global = null,
_on_popstate: ?js.Function.Global = null,
_on_hashchange: ?js.Function.Global = null,
_on_error: ?js.Function.Global = null,
_on_blur: ?js.Function.Global = null,
_on_focus: ?js.Function.Global = null,
_on_resize: ?js.Function.Global = null,
_on_scroll: ?js.Function.Global = null,
_on_message: ?js.Function.Global = null,
_on_rejection_handled: ?js.Function.Global = null,
_on_unhandled_rejection: ?js.Function.Global = null,
_reporting_error: bool = false,
_current_event: ?*Event = null,
_location: *Location,
_timers: Timers = .{},
_scheduler: Scheduler = .{},
_launch_queue: LaunchQueue = .{},
_picture_in_picture: chrome_env.DocumentPictureInPicture = .{},
_custom_elements: CustomElementRegistry = .{},
_scroll_pos: struct {
    x: u32,
    y: u32,
    state: enum {
        scroll,
        end,
        done,
    },
} = .{
    .x = 0,
    .y = 0,
    .state = .done,
},
// A cross origin wrapper for this window
_cross_origin_wrapper: CrossOriginWindow,
// Stable address so a cached `contentWindow.location` survives reuse.
_cross_origin_location: CrossOriginLocation = undefined,

// The Window that called window.open to create this one. Null for the root
// window, for noopener popups, and cleared if the opener is torn down while
// we're still alive. Only valid if `!_opener.?._closed`.
_opener: ?*Window = null,

// True after window.close. The Frame itself stays alive (parked in
// page.closed_frames until Page.deinit) so cached references to this Window
// don't dangle, but the popup is neutered: dropped from page.popups, its
// transfers aborted, scheduler reset, and unreachable for events / name lookup.
_closed: bool = false,

// Popup name (owned by page.arena)
_name: []const u8 = "",

pub fn asEventTarget(self: *Window) *EventTarget {
    return self._proto;
}

pub fn getEvent(self: *const Window) ?*Event {
    return self._current_event;
}

pub fn setEvent(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "event");
}

pub fn getSelf(self: *Window) *Window {
    return self;
}

pub fn getWindow(self: *Window) *Window {
    return self;
}

pub fn getOpener(self: *Window, frame: *Frame) ?Access {
    const opener = self._opener orelse return null;
    if (opener._closed) return null;
    return Access.init(frame.window, opener);
}

// Per the HTML spec's opener setter: null disowns the opener (the accessor
// stays in place and the getter now returns null); any other value redefines
// the property as an own data property, like [Replaceable].
pub fn setOpener(self: *Window, value: js.Value) void {
    if (value.isNull()) {
        self._opener = null;
        return;
    }
    self.replaceGlobalProperty(value, "opener");
}

pub fn getClosed(self: *const Window) bool {
    return self._closed;
}

pub fn getName(self: *const Window) []const u8 {
    return self._name;
}

pub fn setName(self: *Window, name: []const u8, frame: *Frame) !void {
    // Store in the Page's frame arena so the slice outlives any call_arena.
    self._name = try frame.arena.dupe(u8, name);
}

pub fn getTop(self: *Window, frame: *Frame) Access {
    var p = self._frame;
    while (p.parent) |parent| {
        p = parent;
    }
    return Access.init(frame.window, p.window);
}

pub fn getParent(self: *Window, frame: *Frame) Access {
    if (self._frame.parent) |p| {
        return Access.init(frame.window, p.window);
    }
    return .{ .window = self };
}

pub fn getDocument(self: *Window) *Document {
    return self._document;
}

pub fn getConsole(self: *Window) *Console {
    return &self._console;
}

pub fn setConsole(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "console");
}

pub fn setSelf(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "self");
}

pub fn setFrames(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "frames");
}

pub fn setParent(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "parent");
}

pub fn setLength(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "length");
}

pub fn setInnerWidth(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "innerWidth");
}

pub fn setInnerHeight(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "innerHeight");
}

pub fn setScrollX(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "scrollX");
}

pub fn setScrollY(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "scrollY");
}

pub fn setPageXOffset(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "pageXOffset");
}

pub fn setPageYOffset(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "pageYOffset");
}

pub fn getNavigator(self: *Window) *Navigator {
    return &self._navigator;
}

pub fn getTrustedTypes(self: *Window) *TrustedTypes.TrustedTypePolicyFactory {
    return &self._trusted_types;
}

pub fn getChrome(self: *Window, exec: *Execution) ?*Chrome {
    if (!fingerprint.isChromeLike()) return null;
    if (self._chrome) |chrome| return chrome;
    const chrome = exec._factory.create(Chrome{}) catch return null;
    self._chrome = chrome;
    return chrome;
}

pub fn getSpeechSynthesis(self: *Window) *SpeechSynthesis {
    return &self._speech;
}

pub fn noteUserActivation(self: *Window) void {
    self._user_activation_sticky = true;
    self._user_activation_transient = true;
}

pub fn getClientInformation(self: *Window) *Navigator {
    return &self._navigator;
}

pub fn getExternal(self: *Window) *External {
    return &self._external;
}

pub fn getStyleMedia(self: *Window) *StyleMedia {
    return &self._style_media;
}

pub fn getOffscreenBuffering(_: *const Window) bool {
    return true;
}

/// Chrome still exposes the prefixed File System API. The challenge only
/// tests that the function exists.
pub fn webkitRequestFileSystem(_: *Window, _: js.Value, _: js.Value, _: ?js.Function, _: ?js.Function) void {}

pub fn webkitResolveLocalFileSystemURL(_: *Window, _: js.Value, _: ?js.Function, _: ?js.Function) void {}

pub fn getTemporary(_: *const Window) u32 {
    return 0;
}

pub fn getPersistent(_: *const Window) u32 {
    return 1;
}

pub fn getDefaultStatus(_: *const Window) []const u8 {
    return "";
}

pub fn getStatus(_: *const Window) []const u8 {
    return "";
}

pub fn setStatus(_: *Window, _: ?[]const u8) void {}

pub fn getCredentialless(_: *const Window) bool {
    return false;
}

/// Present on Chrome's `for...in window` list. The challenge records the name.
pub fn chromePresence(_: *Window) void {}

pub fn chromeNull(_: *Window) ?bool {
    return null;
}

pub fn chromeHandlerGet(_: *Window) ?js.Function.Global {
    return null;
}

pub fn chromeHandlerSet(_: *Window, _: ?FunctionSetter) void {}

pub fn getLocationbar(self: *Window) *BarProp {
    return &self._bars[0];
}
pub fn getMenubar(self: *Window) *BarProp {
    return &self._bars[1];
}
pub fn getPersonalbar(self: *Window) *BarProp {
    return &self._bars[2];
}
pub fn getScrollbars(self: *Window) *BarProp {
    return &self._bars[3];
}
pub fn getStatusbar(self: *Window) *BarProp {
    return &self._bars[4];
}
pub fn getToolbar(self: *Window) *BarProp {
    return &self._bars[5];
}

pub fn getIsSecureContext(self: *const Window) bool {
    return URL.isPotentiallyTrustworthy(self._frame.url);
}

pub fn getCrossOriginIsolated(_: *const Window) bool {
    return false;
}

pub fn getOriginAgentCluster(_: *const Window) bool {
    // Chrome reports true on this https document.
    return true;
}

pub fn getLaunchQueue(self: *Window) *LaunchQueue {
    return &self._launch_queue;
}

pub fn getDocumentPictureInPicture(self: *Window) *chrome_env.DocumentPictureInPicture {
    return &self._picture_in_picture;
}

pub fn getScheduler(self: *Window) *Scheduler {
    return &self._scheduler;
}

pub fn getModelContext(self: *Window) *ModelContext {
    return &self._model_context;
}

pub fn getScreen(self: *Window) *Screen {
    return self._screen;
}

pub fn setScreen(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "screen");
}

pub fn getVisualViewport(self: *const Window) *VisualViewport {
    return self._visual_viewport;
}

pub fn setVisualViewport(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "visualViewport");
}

pub fn getCrypto(self: *Window) *Crypto {
    return &self._crypto;
}

pub fn getCSS(self: *Window) *CSS {
    return &self._css;
}

pub fn getPerformance(self: *Window) *Performance {
    return &self._performance;
}

comptime {
    // An embedded object at offset 0 has the Window's address and is returned
    // as the window by the identity map.
    for ([_][]const u8{
        "_performance", "_navigator",     "_crypto",   "_css",
        "_console",     "_trusted_types", "_external", "_speech",
        "_style_media", "_model_context",
    }) |name| {
        if (@offsetOf(Window, name) == 0) @compileError(name ++ " aliases Window");
    }
}

pub fn setPerformance(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "performance");
}

fn bucketForOrigin(self: *Window) *storage.Bucket {
    return self._frame._session.storage_shed.getOrPut(
        self._frame._session.browser.app.allocator,
        self._frame.js.origin.key,
    ) catch @panic("OOM");
}

pub fn getLocalStorage(self: *Window) *storage.Lookup {
    return &self.bucketForOrigin().local;
}

pub fn getSessionStorage(self: *Window) *storage.Lookup {
    return self.bucketForOrigin().forTab(self._frame.storageTab()) catch @panic("OOM");
}

pub fn getCaches(self: *Window, exec: *const Execution) !?*CacheStorage {
    if (!self.getIsSecureContext() or exec.origin() == null) return null;
    if (self._cache_storage) |store| return store;
    const store = try exec._factory.create(CacheStorage{});
    self._cache_storage = store;
    return store;
}

pub fn getCookieStore(self: *Window, exec: *Execution) !*CookieStore {
    if (self._cookie_store) |cs| return cs;
    const cs = try exec._factory.eventTarget(CookieStore{ ._proto = undefined });
    try cs.attach(exec);
    self._cookie_store = cs;
    return cs;
}

pub fn getIndexedDB(self: *Window, exec: *Execution) !*idb.IDBFactory {
    if (self._idb_factory) |f| {
        return f;
    }
    const f = try exec._factory.create(idb.IDBFactory{});
    self._idb_factory = f;
    return f;
}

pub fn getOrigin(self: *const Window) []const u8 {
    return self._frame.origin orelse "null";
}

pub fn setOrigin(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "origin");
}

pub fn getSelection(self: *const Window) *Selection {
    return &self._document._selection;
}

pub fn getFrameElement(self: *const Window) ?*Element.Html.IFrame {
    const iframe = self._frame.iframe orelse return null;
    const parent = self._frame.parent orelse return null;
    // A cross-origin child cannot see the embedding element. Turnstile reads
    // frameElement from challenges.cloudflare.com and expects null.
    if (self._frame.js.origin != parent.js.origin) return null;
    return iframe;
}

pub fn getLocation(self: *const Window) *Location {
    return self._location;
}

pub fn setLocation(self: *Window, url: [:0]const u8, frame: *Frame) !void {
    return frame.scheduleNavigation(url, .{ .reason = .script, .kind = .{ .push = null } }, .{ .script = self._frame });
}

pub fn getHistory(_: *Window, frame: *Frame) *History {
    return &frame._session.history;
}

pub fn getNavigation(_: *Window, frame: *Frame) *Navigation {
    return frame._session.navigation;
}

pub fn setNavigation(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "navigation");
}

pub fn getCustomElements(self: *Window) *CustomElementRegistry {
    return &self._custom_elements;
}

pub fn getOnLoad(self: *const Window) ?js.Function.Global {
    return self._on_load;
}

pub fn setOnLoad(self: *Window, setter: ?FunctionSetter) void {
    self._on_load = getFunctionFromSetter(setter);
}

pub fn getOnPageShow(self: *const Window) ?js.Function.Global {
    return self._on_pageshow;
}

pub fn setOnPageShow(self: *Window, setter: ?FunctionSetter) void {
    self._on_pageshow = getFunctionFromSetter(setter);
}

pub fn getOnPopState(self: *const Window) ?js.Function.Global {
    return self._on_popstate;
}

pub fn setOnPopState(self: *Window, setter: ?FunctionSetter) void {
    self._on_popstate = getFunctionFromSetter(setter);
}

pub fn getOnHashChange(self: *const Window) ?js.Function.Global {
    return self._on_hashchange;
}

pub fn setOnHashChange(self: *Window, setter: ?FunctionSetter) void {
    self._on_hashchange = getFunctionFromSetter(setter);
}

pub fn getOnError(self: *const Window) ?js.Function.Global {
    return self._on_error;
}

pub fn setOnError(self: *Window, setter: ?FunctionSetter) void {
    self._on_error = getFunctionFromSetter(setter);
}

pub fn getOnBlur(self: *const Window) ?js.Function.Global {
    return self._on_blur;
}

pub fn setOnBlur(self: *Window, setter: ?FunctionSetter) void {
    self._on_blur = getFunctionFromSetter(setter);
}

pub fn getOnFocus(self: *const Window) ?js.Function.Global {
    return self._on_focus;
}

pub fn setOnFocus(self: *Window, setter: ?FunctionSetter) void {
    self._on_focus = getFunctionFromSetter(setter);
}

pub fn getOnResize(self: *const Window) ?js.Function.Global {
    return self._on_resize;
}

pub fn setOnResize(self: *Window, setter: ?FunctionSetter) void {
    self._on_resize = getFunctionFromSetter(setter);
}

pub fn getOnScroll(self: *const Window) ?js.Function.Global {
    return self._on_scroll;
}

pub fn setOnScroll(self: *Window, setter: ?FunctionSetter) void {
    self._on_scroll = getFunctionFromSetter(setter);
}

// Stored in the frame's attribute-listener map (like element and ShadowRoot
// property handlers), which the dispatch propagation path consults for any
// event target.
pub fn getOnClick(self: *Window) ?js.Function.Global {
    return self._frame._event_target_attr_listeners.get(.{ .target = self.asEventTarget(), .handler = .onclick });
}

pub fn setOnClick(self: *Window, setter: ?FunctionSetter) !void {
    if (getFunctionFromSetter(setter)) |cb| {
        try self._frame._event_target_attr_listeners.put(self._frame.arena, .{ .target = self.asEventTarget(), .handler = .onclick }, cb);
    } else {
        _ = self._frame._event_target_attr_listeners.remove(.{ .target = self.asEventTarget(), .handler = .onclick });
    }
}

// The "window-reflecting body element event handler set" (HTML spec): these
// event handlers of body and frameset elements are aliases for the Window's.
// Returns the Window storage slot for the given content attribute name, or
// null if the attribute isn't part of the set.
fn windowReflectingHandler(self: *Window, name: lp.String) ?*?js.Function.Global {
    if (name.eql(comptime .wrap("onblur"))) return &self._on_blur;
    if (name.eql(comptime .wrap("onerror"))) return &self._on_error;
    if (name.eql(comptime .wrap("onfocus"))) return &self._on_focus;
    if (name.eql(comptime .wrap("onload"))) return &self._on_load;
    if (name.eql(comptime .wrap("onresize"))) return &self._on_resize;
    if (name.eql(comptime .wrap("onscroll"))) return &self._on_scroll;
    return null;
}

// Applies a window-reflecting content attribute (set on a body or frameset
// element) to the Window's event handler. A null value clears the handler.
pub fn setWindowReflectingHandlerFromAttribute(self: *Window, name: lp.String, value: ?[]const u8, frame: *Frame) void {
    const slot = self.windowReflectingHandler(name) orelse return;
    const expr = value orelse {
        slot.* = null;
        return;
    };
    if (frame.js.stringToPersistedFunction(expr, &.{"event"}, &.{})) |func| {
        slot.* = func;
    } else |err| {
        log.err(.js, "window reflecting handler", .{ .err = err, .str = expr });
        slot.* = null;
    }
}

pub fn getOnMessage(self: *const Window) ?js.Function.Global {
    return self._on_message;
}

pub fn setOnMessage(self: *Window, setter: ?FunctionSetter) void {
    self._on_message = getFunctionFromSetter(setter);
}

pub fn getOnRejectionHandled(self: *const Window) ?js.Function.Global {
    return self._on_rejection_handled;
}

pub fn setOnRejectionHandled(self: *Window, setter: ?FunctionSetter) void {
    self._on_rejection_handled = getFunctionFromSetter(setter);
}

pub fn getOnUnhandledRejection(self: *const Window) ?js.Function.Global {
    return self._on_unhandled_rejection;
}

pub fn setOnUnhandledRejection(self: *Window, setter: ?FunctionSetter) void {
    self._on_unhandled_rejection = getFunctionFromSetter(setter);
}

pub fn fetch(self: *const Window, input: Fetch.Input, options: ?Fetch.InitOpts, exec: *const js.Execution) !js.Promise {
    if (try @import("ServiceWorkerContainer.zig").intercept(self._frame, input, options, exec)) |reply| return reply;
    return Fetch.init(input, options, exec);
}

fn timerDelay(delay_ms: ?f64) u32 {
    const d = delay_ms orelse return 0;
    if (!std.math.isFinite(d) or d <= 0) return 0;
    if (d >= 2_147_483_647) return 2_147_483_647;
    return @intFromFloat(d);
}

pub fn setTimeout(self: *Window, handler: js.Value, delay_ms: ?f64, params: []js.Value.Global, exec: *js.Execution) !u32 {
    const cb = try Timers.compileHandler(handler, exec);
    return self._timers.schedule(exec, cb, timerDelay(delay_ms), .{
        .repeat = false,
        .params = params,
        .name = "window.setTimeout",
    });
}

pub fn setInterval(self: *Window, handler: js.Value, delay_ms: ?f64, params: []js.Value.Global, exec: *js.Execution) !u32 {
    const cb = try Timers.compileHandler(handler, exec);
    return self._timers.schedule(exec, cb, timerDelay(delay_ms), .{
        .repeat = true,
        .params = params,
        .name = "window.setInterval",
    });
}

pub fn setImmediate(self: *Window, cb: js.Function.Global, params: []js.Value.Global, exec: *js.Execution) !u32 {
    return self._timers.schedule(exec, cb, 0, .{
        .repeat = false,
        .params = params,
        .name = "window.setImmediate",
    });
}

pub fn requestAnimationFrame(self: *Window, cb: js.Function.Global, exec: *js.Execution) !u32 {
    return self._timers.schedule(exec, cb, 5, .{
        .repeat = false,
        .params = &.{},
        .mode = .animation_frame,
        .name = "window.requestAnimationFrame",
    });
}

pub fn queueMicrotask(_: *Window, cb: js.Function, frame: *Frame) void {
    frame.js.queueMicrotaskFunc(cb);
}

pub fn clearTimeout(self: *Window, id: u32) void {
    self._timers.clear(id);
}

pub fn clearInterval(self: *Window, id: u32) void {
    self._timers.clear(id);
}

pub fn clearImmediate(self: *Window, id: u32) void {
    self._timers.clear(id);
}

pub fn cancelAnimationFrame(self: *Window, id: u32) void {
    self._timers.clear(id);
}

const RequestIdleCallbackOpts = struct {
    timeout: ?u32 = null,
};
pub fn requestIdleCallback(self: *Window, cb: js.Function.Global, opts_: ?RequestIdleCallbackOpts, exec: *js.Execution) !u32 {
    const opts = opts_ orelse RequestIdleCallbackOpts{};
    return self._timers.schedule(exec, cb, opts.timeout orelse 50, .{
        .mode = .idle,
        .repeat = false,
        .params = &.{},
        .blocks_done = false,
        .name = "window.requestIdleCallback",
    });
}

pub fn cancelIdleCallback(self: *Window, id: u32) void {
    self._timers.clear(id);
}

/// Chrome exposes this on Window. The postal challenge only checks that the
/// function exists; decoding a bitmap is not required for that probe.
pub fn createImageBitmap(_: *const Window) void {}

pub fn reportError(self: *Window, err: js.Value, frame: *Frame) !void {
    // Per spec's "in error reporting mode": an exception thrown while an
    // error is being reported (e.g. by an "error" listener) is not reported
    // again, which would otherwise recurse without bound.
    if (self._reporting_error) {
        return;
    }

    frame._page.recordJsError(error.JsException);

    const target = self.asEventTarget();
    if (!frame._event_manager.hasDirectListeners(target, "error", self._on_error)) {
        if (comptime lp.IS_TEST == false) {
            log.warn(.js, "window.reportError", .{
                .message = err.toStringSlice() catch "Unknown error",
            });
        }
        return;
    }

    self._reporting_error = true;
    defer self._reporting_error = false;

    const error_event = try ErrorEvent.initTrusted(comptime .wrap("error"), .{
        .@"error" = try err.persist(),
        .message = err.toStringSlice() catch "Unknown error",
        .bubbles = false,
        .cancelable = true,
    }, frame._page);

    // Invoke window.onerror callback if set (per WHATWG spec, this is called
    // with 5 arguments: message, source, lineno, colno, error)
    // If it returns true, the event is cancelled.
    var prevent_default = false;
    if (self._on_error) |on_error| {
        var ls: js.Local.Scope = undefined;
        frame.js.localScope(&ls);
        defer ls.deinit();

        const local_func = ls.toLocal(on_error);
        const result = local_func.call(js.Value, .{
            error_event._message,
            error_event._filename,
            error_event._line_number,
            error_event._column_number,
            err,
        }) catch null;

        // Per spec: returning true from onerror cancels the event
        if (result) |r| {
            prevent_default = r.isTrue();
        }
    }

    const event = error_event.asEvent();
    event.acquireRef();
    defer event.releaseRef(frame._page);

    event._prevent_default = prevent_default;
    // Pass null as handler: onerror was already called above with 5 args.
    // We still dispatch so that addEventListener('error', ...) listeners fire.
    try frame._event_manager.dispatchDirect(target, event, null, .{
        .context = "window.reportError",
        .run_microtasks = false,
    });

    if (comptime lp.IS_TEST == false) {
        if (!event._prevent_default) {
            log.warn(.js, "window.reportError", .{
                .message = error_event._message,
                .filename = error_event._filename,
                .line_number = error_event._line_number,
                .column_number = error_event._column_number,
            });
        }
    }
}

pub fn matchMedia(_: *const Window, query: []const u8, frame: *Frame) !*MediaQueryList {
    const list = try MediaQueryList.init(query, frame);
    return list;
}

pub fn getComputedStyle(_: *const Window, element: *Element, pseudo_element: ?[]const u8, frame: *Frame) !*CSSStyleProperties {
    // :before/:after get their own cache entry and no warning: our answer
    // (the element's own computed style) is a reasonable default for the
    // common probes
    const pseudo = Element.PseudoElement.parse(pseudo_element orelse "");
    const gop = try frame._element_computed_styles.getOrPut(frame.arena, .{ .element = element, .pseudo = pseudo });
    if (!gop.found_existing) {
        if (pseudo == .other) {
            log.warn(.not_implemented, "window.GetComputedStyle", .{ .pseudo_element = pseudo_element.? });
        }
        gop.value_ptr.* = try CSSStyleProperties.init(element, true, frame);
    }
    return gop.value_ptr.*;
}

// window.open(url?, target?, features?) — v1 scope:
//   * Always creates a new popup Frame on the Page (sibling to the root).
//   * Honors `noopener` / `noreferrer` tokens in `features` (opener=null,
//     return value=null). Geometry (width, height, ...) ignored.
//   * `target` values `_self` / `_parent` / `_top` navigate the current frame.
//     Any other value is treated as a popup name; reusing a live name
//     navigates the existing popup instead of spawning a new one.
//   * `url` empty or missing opens about:blank.
pub fn open(self: *Window, url_: ?[]const u8, target_: ?[]const u8, features_: ?[]const u8, frame: *Frame) !?Access {
    const raw_url = url_ orelse "";
    const target = target_ orelse "";
    const features = features_ orelse "";

    const no_opener = hasFeatureToken(features, "noopener") or hasFeatureToken(features, "noreferrer");

    if (raw_url.len > 0) {
        // Per spec, we should validate the url
        _ = URL.resolve(frame.call_arena, frame.base(), raw_url, .{}) catch |err| switch (err) {
            error.OutOfMemory => |e| return e,
            else => return error.SyntaxError,
        };
    }

    // _self / _parent / _top navigate the current browsing context.
    if (std.ascii.eqlIgnoreCase(target, "_self") or
        std.ascii.eqlIgnoreCase(target, "_parent") or
        std.ascii.eqlIgnoreCase(target, "_top"))
    {
        const nav_target = switch (frame.resolveTargetFrame(target)) {
            .frame => |f| f,
            .blank => unreachable,
        };
        const nav_url = if (raw_url.len == 0) "about:blank" else raw_url;
        try frame.scheduleNavigation(nav_url, .{
            .reason = .script,
            .kind = .{ .push = null },
        }, .{ .script = nav_target });

        if (no_opener) {
            return null;
        }

        return Access.init(frame.window, nav_target.window);
    }

    const page = frame._page;

    // Name-based reuse: if a popup with this name already exists, reuse it.
    // `_blank` is reserved and never reuses.
    const is_named = target.len > 0 and !std.ascii.eqlIgnoreCase(target, "_blank");
    if (is_named) {
        if (page.findPopupByName(target)) |existing| {
            if (raw_url.len > 0) {
                try existing.scheduleNavigation(raw_url, .{
                    .reason = .script,
                    .kind = .{ .push = null },
                }, .{ .script = existing });
            }
            if (no_opener) {
                return null;
            }
            return Access.init(frame.window, existing.window);
        }
    }

    // Spawn a new popup Frame as a sibling of the root.
    const popup = try frame.openPopup(.{
        .url = raw_url,
        .name = target,
        .opener = if (no_opener) null else self,
    });

    if (no_opener) {
        return null;
    }
    return Access.init(frame.window, popup.window);
}

pub fn close(self: *Window) void {
    if (self._closed) {
        return;
    }

    // Per spec, close() is only honored on script-opened windows. That
    // maps exactly to membership in page.popups.
    const frame = self._frame;
    const page = frame._page;

    var popup_index: usize = 0;
    while (popup_index < page.popups.items.len) : (popup_index += 1) {
        if (page.popups.items[popup_index] == frame) {
            break;
        }
    } else return;

    self._closed = true;

    // Any live Window holding us as its opener must drop the reference —
    // our Frame is about to go away, and a stale _frame deref on their
    // side would crash.
    for (page.popups.items) |popup| {
        if (popup.window._opener == self) {
            popup.window._opener = null;
        }
    }
    if (page.frame.window._opener == self) {
        page.frame.window._opener = null;
    }

    _ = page.popups.swapRemove(popup_index);

    // Drop any pending queued navigation for this frame.
    if (frame._queued_navigation != null) {
        for (page.queued_navigation.items, 0..) |f, i| {
            if (f == frame) {
                _ = page.queued_navigation.swapRemove(i);
                break;
            }
        }
    }

    page.session.idb.detachContext(frame.js);
    frame.js.scheduler.reset();
    frame.abortTransfers();

    // Do not teardown the frame. The Window can still be referenced in JS
    // (window.open(...) returns the window). It would be nice to be able to
    // free this now (just like it would be nice to be more pro-active about
    // freeing workers and iframes), but, for now, we don't have the
    // infrastructure to do this safely so doing it on page tear down is our
    // only option.
    page.closed_frames.append(page.frame_arena, frame) catch @panic("OOM");
}

pub fn focus(_: *Window) void {}
pub fn blur(_: *Window) void {}

// CSSOM-View / HTML Window. The main window is the virtual headed window in
// `display.zig`. Like desktop Chrome, script cannot move or resize that
// window; `resizeTo` / `moveTo` stay no-ops. The agent reads the geometry
// and the content-box screenshot. No OS window is opened.
pub fn print(_: *Window) void {}

pub fn resizeTo(_: *Window, _: ?i32, _: ?i32) void {}

pub fn resizeBy(_: *Window, _: ?i32, _: ?i32) void {}

pub fn moveTo(_: *Window, _: ?i32, _: ?i32) void {}

pub fn moveBy(_: *Window, _: ?i32, _: ?i32) void {}

pub fn stop(self: *Window) void {
    self._frame.stopLoading();
}

// Opaque origins serialize to "null", but are not interchangeable. Use
// their per-context key for matching, never for MessageEvent.origin.
fn messageOriginKey(frame: *Frame) []const u8 {
    return frame.origin orelse frame.js.origin.key;
}

fn parseMessageTarget(arena: *lp.Arena, target: []const u8, source: *Frame) !?[]const u8 {
    if (std.mem.eql(u8, target, "*")) return null;
    if (std.mem.eql(u8, target, "/")) return try arena.dupe(u8, messageOriginKey(source));

    const url = @import("../../sys/url.zig");
    var err: i32 = 0;
    const parsed = url.url_parse(target.ptr, target.len, &err) orelse return error.SyntaxError;
    defer url.url_free(parsed);
    const origin = url.url_get_origin(parsed);
    defer origin.deinit();
    return try arena.dupe(u8, origin.slice());
}

pub fn postMessage(self: *Window, message: js.Value, target: ?js.Value, transfer: ?[]const *MessagePort, frame: *Frame) !void {
    _ = frame;
    // Web IDL: postMessage(message, targetOrigin) and
    // postMessage(message, { targetOrigin, transfer }). The options bag used
    // to be coerced to the string "[object Object]" (and a 3rd-arg transfer
    // read as an array could TypeError). We accept both forms.
    var ports = transfer;
    var target_origin: []const u8 = "/";
    if (target) |t| {
        if (t.isObject() and transfer == null) {
            const value = try t.toObject().get("targetOrigin");
            if (!value.isUndefined()) target_origin = try value.toStringSlice();
            const tv = try t.toObject().get("transfer");
            if (!tv.isNullOrUndefined()) {
                ports = tv.local.jsValueToZig([]const *MessagePort, tv) catch null;
            }
        } else if (!t.isUndefined()) {
            target_origin = try t.toStringSlice();
        }
    }

    const target_frame = self._frame;
    const source_window = target_frame.js.getIncumbent().window;

    const arena = try target_frame.getArena(.medium, "Window.postMessage");
    errdefer arena.release();

    const expected_origin = try parseMessageTarget(arena, target_origin, source_window._frame);

    // StructuredSerialize runs synchronously (per spec): clone the message into
    // the target window's realm now. The receiver gets a fresh, independent copy
    // minted in its own realm (not the source realm's object), an unserializable
    // value throws a DataCloneError to the caller, and the source-realm temp
    // doesn't leak into the destination context. Mirrors Worker.postMessage.
    const cloned = blk: {
        var ls: js.Local.Scope = undefined;
        target_frame.js.localScope(&ls);
        defer ls.deinit();

        // Contain any V8 exception from a failed serialization so it surfaces as
        // a clean DataCloneError; deinit() (no rethrow) clears it.
        var try_catch: js.TryCatch = undefined;
        try_catch.init(&ls.local);
        defer try_catch.deinit();

        const c = message.structuredCloneTo(&ls.local) catch {
            return error.DataClone;
        };
        break :blk try c.persist();
    };
    errdefer cloned.release();

    // Prefer the browsing-context origin over location.href: an about:blank
    // iframe keeps url == "about:blank" but inherits the creator origin.
    const origin = source_window.getOrigin();
    const callback = try arena.create(PostMessageCallback);
    callback.* = .{
        .arena = arena,
        .message = cloned,
        .frame = target_frame,
        .source = source_window,
        .expected_origin = expected_origin,
        .origin = try arena.dupe(u8, origin),
        .ports = if (ports) |t| try arena.dupe(*MessagePort, t) else &.{},
    };

    try target_frame.js.scheduler.add(callback, PostMessageCallback.run, 0, .{
        .name = "postMessage",
        .finalizer = PostMessageCallback.cancelled,
    });
}

const base64 = @import("encoding/base64.zig");
pub fn btoa(_: *const Window, input: base64.BinInput, frame: *Frame) ![]const u8 {
    return base64.encode(frame.local_arena, input);
}

pub fn atob(_: *const Window, input: base64.BinInput, frame: *Frame) !js.String.OneByte {
    const decoded = try base64.decode(frame.local_arena, input);
    return .{ .bytes = decoded };
}

pub fn structuredClone(_: *const Window, value: js.Value) !js.Value {
    // the serializer already threw (e.g. a DataCloneError); keep it
    return value.structuredClone() catch error.TryCatchRethrow;
}

pub fn getFrame(self: *Window, idx: usize) !?*Window {
    const frame = self._frame;
    const frames = frame.child_frames.items;
    if (idx >= frames.len) {
        return null;
    }

    if (frame.child_frames_sorted == false) {
        std.mem.sort(*Frame, frames, {}, struct {
            fn lessThan(_: void, a: *Frame, b: *Frame) bool {
                const iframe_a = a.iframe orelse return false;
                const iframe_b = b.iframe orelse return true;

                const pos = iframe_a.asNode().compareDocumentPosition(iframe_b.asNode());
                // Return true if a precedes b (a should come before b in sorted order)
                return (pos & 0x04) != 0; // FOLLOWING bit: b follows a
            }
        }.lessThan);
        frame.child_frames_sorted = true;
    }
    return frames[idx].window;
}

pub fn getFramesLength(self: *const Window) u32 {
    return @intCast(self._frame.child_frames.items.len);
}

pub fn getScrollX(self: *const Window) u32 {
    return self._scroll_pos.x;
}

pub fn getScrollY(self: *const Window) u32 {
    return self._scroll_pos.y;
}

pub fn getInnerWidth(_: *const Window, frame: *Frame) u32 {
    const v = frame.frameViewport().width;
    noteViewport("window.innerWidth", frame, v);
    return v;
}

// Faux-layout viewport height, used to decide whether an element is already
// within view (e.g. scrollIntoViewIfNeeded).
pub fn getInnerHeight(_: *const Window, frame: *Frame) u32 {
    const v = frame.frameViewport().height;
    noteViewport("window.innerHeight", frame, v);
    return v;
}

fn noteViewport(comptime api: []const u8, frame: *Frame, value: u32) void {
    var num: [16]u8 = undefined;
    const shown = std.fmt.bufPrint(&num, "{d}", .{value}) catch "0";
    const url = frame.url;
    const n = @min(url.len, 96);
    @import("../sdk_trace.zig").tapCall(api, url[0..n], shown);
}

pub fn getDevicePixelRatio(_: *const Window, frame: *Frame) f64 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.f64Val(.device_scale_factor)) |n| break :blk n;
        }
        break :blk frame._page.getViewport().scale;
    };
    return @import("../sdk_trace.zig").tapF64("window.devicePixelRatio", v);
}

// A fresh navigation reports the window rect as 0 for the whole parser turn.
// Chrome publishes outerWidth/outerHeight on a later task, after
// document.readyState has left "loading". The top document is the one that
// owns the rect: an iframe's outerWidth is the top window's.
fn outerBoxPublished(self: *const Window) bool {
    var frame = self._frame;
    while (frame.parent) |parent| frame = parent;
    return frame.document._ready_state != .loading;
}

pub fn getOuterWidth(self: *const Window, _: *Frame) u32 {
    const v = blk: {
        if (!outerBoxPublished(self)) break :blk 0;
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.outer_width)) |n| break :blk n;
            if (snap.u32Val(.screen_width)) |n| break :blk n;
        }
        break :blk @import("../display.zig").outer_width;
    };
    return @import("../sdk_trace.zig").tapU32("window.outerWidth", v);
}

pub fn getOuterHeight(self: *const Window, _: *Frame) u32 {
    const v = blk: {
        if (!outerBoxPublished(self)) break :blk 0;
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.outer_height)) |n| break :blk n;
            if (snap.u32Val(.screen_height)) |n| break :blk n;
        }
        break :blk @import("../display.zig").outer_height;
    };
    return @import("../sdk_trace.zig").tapU32("window.outerHeight", v);
}

pub fn getScreenX(self: *const Window) u32 {
    // Same gate as outerWidth: while the document is loading, Chrome still
    // reports the window at the origin. The captured desktop sits at (10, 10)
    // only after load.
    if (!outerBoxPublished(self)) return 0;
    if (fingerprint.get()) |snap| {
        if (snap.u32Val(.screen_x)) |v| return v;
    }
    return 0;
}

pub fn getScreenY(self: *const Window) u32 {
    if (!outerBoxPublished(self)) return 0;
    if (fingerprint.get()) |snap| {
        if (snap.u32Val(.screen_y)) |v| return v;
    }
    return 0;
}

pub fn setDevicePixelRatio(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "devicePixelRatio");
}

pub fn setOuterWidth(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "outerWidth");
}

pub fn setOuterHeight(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "outerHeight");
}

pub fn setScreenX(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "screenX");
}

pub fn setScreenY(self: *Window, value: js.Value) void {
    self.replaceGlobalProperty(value, "screenY");
}

const ScrollToOpts = union(enum) {
    x: i32,
    opts: Opts,

    const Opts = struct {
        behavior: []const u8 = "",
        left: i32,
        top: i32,
    };
};
pub fn scrollTo(self: *Window, opts: ScrollToOpts, y: ?i32, frame: *Frame) !void {
    const new_x: u32, const new_y: u32 = switch (opts) {
        .x => |x| .{ @intCast(@max(x, 0)), @intCast(@max(0, y orelse 0)) },
        .opts => |o| .{ @intCast(@max(0, o.left)), @intCast(@max(0, o.top)) },
    };

    if (new_x == self._scroll_pos.x and new_y == self._scroll_pos.y) {
        return;
    }

    self._scroll_pos.x = new_x;
    self._scroll_pos.y = new_y;
    self._scroll_pos.state = .scroll;
    Frame.observers.scheduleIntersectionChecks(frame);

    // We dispatch scroll event asynchronously after 10ms. So we can throttle
    // them.
    try frame.js.scheduler.add(
        frame,
        struct {
            fn dispatch(_frame: *anyopaque) anyerror!?u32 {
                const f: *Frame = @ptrCast(@alignCast(_frame));
                const pos = &f.window._scroll_pos;
                // If the state isn't scroll, we can ignore safely to throttle
                // the events.
                if (pos.state != .scroll) {
                    return null;
                }

                const event = try Event.initTrusted(comptime .wrap("scroll"), .{ .bubbles = true }, f._page);
                try f._event_manager.dispatch(f.document.asEventTarget(), event);
                pos.state = .end;

                return null;
            }
        }.dispatch,
        10,
        .{ .blocks_done = false },
    );
    // We dispatch scrollend event asynchronously after 20ms.
    try frame.js.scheduler.add(
        frame,
        struct {
            fn dispatch(_frame: *anyopaque) anyerror!?u32 {
                const f: *Frame = @ptrCast(@alignCast(_frame));
                const pos = &f.window._scroll_pos;
                // Dispatch only if the state is .end.
                // If a scroll is pending, retry in 10ms.
                // If the state is .end, the event has been dispatched, so
                // ignore safely.
                switch (pos.state) {
                    .scroll => return 10,
                    .end => {},
                    .done => return null,
                }
                const event = try Event.initTrusted(comptime .wrap("scrollend"), .{ .bubbles = true }, f._page);
                try f._event_manager.dispatch(f.document.asEventTarget(), event);
                pos.state = .done;

                return null;
            }
        }.dispatch,
        20,
        .{ .blocks_done = false },
    );
}

pub fn scrollBy(self: *Window, opts: ScrollToOpts, y: ?i32, frame: *Frame) !void {
    // The scroll is relative to the current position. So compute to new
    // absolute position.
    var absx: i32 = undefined;
    var absy: i32 = undefined;
    switch (opts) {
        .x => |x| {
            absx = @as(i32, @intCast(self._scroll_pos.x)) + x;
            absy = @as(i32, @intCast(self._scroll_pos.y)) + (y orelse 0);
        },
        .opts => |o| {
            absx = @as(i32, @intCast(self._scroll_pos.x)) + o.left;
            absy = @as(i32, @intCast(self._scroll_pos.y)) + o.top;
        },
    }
    return self.scrollTo(.{ .x = absx }, absy, frame);
}

// only exposed when the binary is built with the -Dwpt_extensions flag
pub fn getWebDriver(_: *const Window) @import("WebDriver.zig") {
    return .{};
}

pub fn unhandledPromiseRejection(self: *Window, no_handler: bool, rejection: js.PromiseRejection, frame: *Frame) !void {
    if (comptime lp.IS_DEBUG) {
        log.debug(.js, "unhandled rejection", .{
            .target = "window",
            .value = rejection.reason(),
            .stack = rejection.local.stackTrace() catch |err| @errorName(err) orelse "???",
        });
    }

    const event_name, const attribute_callback = blk: {
        if (no_handler) {
            break :blk .{ "unhandledrejection", self._on_unhandled_rejection };
        }
        break :blk .{ "rejectionhandled", self._on_rejection_handled };
    };

    if (no_handler) {
        frame._page.recordJsError(error.JsException);
    }

    const target = self.asEventTarget();
    if (frame._event_manager.hasDirectListeners(target, event_name, attribute_callback)) {
        const event = (try @import("event/PromiseRejectionEvent.zig").init(event_name, .{
            .reason = if (rejection.reason()) |r| try r.persist() else null,
            .promise = try rejection.promise().persist(),
        }, frame._page)).asEvent();
        try frame._event_manager.dispatchDirect(target, event, attribute_callback, .{ .context = "window.unhandledrejection" });
    }
}

// Some properties are readonly but [Replaceable]. They get assigned as own
// data properties on the underlying v8::object that represents the global (the
// Window)
fn replaceGlobalProperty(self: *Window, value: js.Value, comptime name: []const u8) void {
    const global = self._frame.js.globalObject(value.local);
    _ = global.defineOwnProperty(name, value, 0);
}

pub const Access = union(enum) {
    window: *Window,
    cross_origin: *CrossOriginWindow,

    pub fn init(callee: *Window, accessing: *Window) Access {
        if (callee == accessing) {
            // common enough that it's worth the check
            return .{ .window = accessing };
        }

        if (callee._frame.js.origin == accessing._frame.js.origin) {
            // two different windows, but same origin, return the full window
            return .{ .window = accessing };
        }

        return .{ .cross_origin = &accessing._cross_origin_wrapper };
    }
};

const PostMessageCallback = struct {
    frame: *Frame,
    source: *Window,
    arena: *lp.Arena,
    origin: []const u8,
    expected_origin: ?[]const u8,
    message: js.Value.Global,
    ports: []const *MessagePort,

    fn deinit(self: *PostMessageCallback) void {
        self.arena.release();
    }

    // Called by the scheduler if the task is dropped before it runs. `run` and
    // `cancelled` are mutually exclusive, so the temp is released exactly once.
    fn cancelled(ctx: *anyopaque) void {
        const self: *PostMessageCallback = @ptrCast(@alignCast(ctx));
        self.message.release();
        self.deinit();
    }

    fn run(ctx: *anyopaque) !?u32 {
        const self: *PostMessageCallback = @ptrCast(@alignCast(ctx));
        defer self.deinit();

        const frame = self.frame;
        const window = frame.window;

        // The target may have navigated since the message was queued.
        if (self.expected_origin) |expected| {
            if (!std.mem.eql(u8, expected, messageOriginKey(frame))) {
                self.message.release();
                return null;
            }
        }

        const event_target = window.asEventTarget();

        // The MessageEvent takes ownership of the cloned temp and releases it on
        // teardown; if there are no listeners, release it here so it doesn't leak.
        if (!frame._event_manager.hasDirectListeners(event_target, "message", window._on_message)) {
            self.message.release();
            return null;
        }

        const event = (MessageEvent.initTrusted(comptime .wrap("message"), .{
            .data = .{ .value = self.message },
            .origin = self.origin,
            .source = .{ .window = self.source },
            .ports = self.ports,
            .bubbles = false,
            .cancelable = false,
        }, frame._page) catch |err| {
            self.message.release();
            return err;
        }).asEvent();
        try frame._event_manager.dispatchDirect(event_target, event, window._on_message, .{ .context = "window.postMessage" });

        return null;
    }
};

pub const FunctionSetter = union(enum) {
    func: js.Function.Global,
    anything: js.Value,
};

// window.onload = {}; doesn't fail, but it doesn't do anything.
// seems like setting to null is ok (though, at least on Firefix, it preserves
// the original value, which we could do, but why?)
pub fn getFunctionFromSetter(setter_: ?FunctionSetter) ?js.Function.Global {
    const setter = setter_ orelse return null;
    return switch (setter) {
        .func => |func| func, // Already a Global from bridge auto-conversion
        .anything => null,
    };
}

// Checks whether a window.open features string contains a token, matched
// case-insensitively on whole-token boundaries (comma or whitespace separated).
// The features syntax is legacy and loose; the only tokens we interpret are
// noopener and noreferrer.
fn hasFeatureToken(features: []const u8, token: []const u8) bool {
    var it = std.mem.tokenizeAny(u8, features, " \t\r\n,");
    while (it.next()) |raw| {
        // Trim a trailing =value if present — we only need the key.
        const key = if (std.mem.indexOfScalarPos(u8, raw, 0, '=')) |eq| raw[0..eq] else raw;
        if (std.ascii.eqlIgnoreCase(key, token)) return true;
    }
    return false;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Window);

    pub const Meta = struct {
        pub const name = "Window";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const window = bridge.accessor(Window.getWindow, null, .{});

    pub const self = bridge.accessor(Window.getWindow, Window.setSelf, .{});

    pub const document = bridge.accessor(Window.getDocument, null, .{ .cache = .{ .internal = 1 }, .deletable = false });

    pub const name = bridge.accessor(Window.getName, Window.setName, .{});

    pub const location = bridge.accessor(Window.getLocation, Window.setLocation, .{ .deletable = false });

    pub const customElements = bridge.accessor(Window.getCustomElements, null, .{});

    pub const history = bridge.accessor(Window.getHistory, null, .{});

    pub const navigation = bridge.accessor(Window.getNavigation, Window.setNavigation, .{});

    pub const locationbar = bridge.accessor(Window.getLocationbar, null, .{});

    pub const menubar = bridge.accessor(Window.getMenubar, null, .{});

    pub const personalbar = bridge.accessor(Window.getPersonalbar, null, .{});

    pub const scrollbars = bridge.accessor(Window.getScrollbars, null, .{});

    pub const statusbar = bridge.accessor(Window.getStatusbar, null, .{});

    pub const toolbar = bridge.accessor(Window.getToolbar, null, .{});

    pub const status = bridge.accessor(Window.getStatus, Window.setStatus, .{});

    pub const closed = bridge.accessor(Window.getClosed, null, .{});

    pub const frames = bridge.accessor(Window.getWindow, Window.setFrames, .{});

    pub const length = bridge.accessor(Window.getFramesLength, Window.setLength, .{});

    pub const top = bridge.accessor(Window.getTop, null, .{});

    pub const opener = bridge.accessor(Window.getOpener, Window.setOpener, .{});

    pub const parent = bridge.accessor(Window.getParent, Window.setParent, .{});

    // [LegacyUnforgeable]: own property of the window, not of Window.prototype.
    // Turnstile redefines a configurable frameElement and then reads undefined.
    pub const frameElement = bridge.accessor(Window.getFrameElement, null, .{ .unforgeable = true, .deletable = false });

    pub const navigator = bridge.accessor(Window.getNavigator, null, .{});

    pub const origin = bridge.accessor(Window.getOrigin, Window.setOrigin, .{});

    pub const external = bridge.accessor(Window.getExternal, null, .{});

    pub const screen = bridge.accessor(Window.getScreen, Window.setScreen, .{});

    pub const innerWidth = bridge.accessor(Window.getInnerWidth, Window.setInnerWidth, .{});

    pub const innerHeight = bridge.accessor(Window.getInnerHeight, Window.setInnerHeight, .{});

    pub const scrollX = bridge.accessor(Window.getScrollX, Window.setScrollX, .{});

    pub const pageXOffset = bridge.accessor(Window.getScrollX, Window.setPageXOffset, .{});

    pub const scrollY = bridge.accessor(Window.getScrollY, Window.setScrollY, .{});

    pub const pageYOffset = bridge.accessor(Window.getScrollY, Window.setPageYOffset, .{});

    pub const visualViewport = bridge.accessor(Window.getVisualViewport, Window.setVisualViewport, .{});

    pub const screenX = bridge.accessor(Window.getScreenX, Window.setScreenX, .{});

    pub const screenY = bridge.accessor(Window.getScreenY, Window.setScreenY, .{});

    pub const outerWidth = bridge.accessor(Window.getOuterWidth, Window.setOuterWidth, .{});

    pub const outerHeight = bridge.accessor(Window.getOuterHeight, Window.setOuterHeight, .{});

    pub const devicePixelRatio = bridge.accessor(Window.getDevicePixelRatio, Window.setDevicePixelRatio, .{});

    pub const onpagereveal = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const event = bridge.accessor(Window.getEvent, Window.setEvent, .{ .null_as_undefined = true });

    pub const clientInformation = bridge.accessor(Window.getClientInformation, null, .{});

    pub const screenLeft = bridge.accessor(Window.getScreenX, Window.setScreenX, .{});

    pub const screenTop = bridge.accessor(Window.getScreenY, Window.setScreenY, .{});

    pub const styleMedia = bridge.accessor(Window.getStyleMedia, null, .{});

    pub const onsearch = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onappinstalled = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onbeforeinstallprompt = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onabort = bridge.accessor(handlerAccessor(.onabort).get, handlerAccessor(.onabort).set, .{});

    pub const onbeforeinput = bridge.accessor(handlerAccessor(.onbeforeinput).get, handlerAccessor(.onbeforeinput).set, .{});

    pub const onbeforematch = bridge.accessor(handlerAccessor(.onbeforematch).get, handlerAccessor(.onbeforematch).set, .{});

    pub const onbeforetoggle = bridge.accessor(handlerAccessor(.onbeforetoggle).get, handlerAccessor(.onbeforetoggle).set, .{});

    pub const onblur = bridge.accessor(Window.getOnBlur, Window.setOnBlur, .{});

    pub const oncancel = bridge.accessor(handlerAccessor(.oncancel).get, handlerAccessor(.oncancel).set, .{});

    pub const oncanplay = bridge.accessor(handlerAccessor(.oncanplay).get, handlerAccessor(.oncanplay).set, .{});

    pub const oncanplaythrough = bridge.accessor(handlerAccessor(.oncanplaythrough).get, handlerAccessor(.oncanplaythrough).set, .{});

    pub const onchange = bridge.accessor(handlerAccessor(.onchange).get, handlerAccessor(.onchange).set, .{});

    pub const onclick = bridge.accessor(Window.getOnClick, Window.setOnClick, .{});

    pub const onclose = bridge.accessor(handlerAccessor(.onclose).get, handlerAccessor(.onclose).set, .{});

    pub const oncommand = bridge.accessor(handlerAccessor(.oncommand).get, handlerAccessor(.oncommand).set, .{});

    pub const oncontentvisibilityautostatechange = bridge.accessor(handlerAccessor(.oncontentvisibilityautostatechange).get, handlerAccessor(.oncontentvisibilityautostatechange).set, .{});

    pub const oncontextlost = bridge.accessor(handlerAccessor(.oncontextlost).get, handlerAccessor(.oncontextlost).set, .{});

    pub const oncontextmenu = bridge.accessor(handlerAccessor(.oncontextmenu).get, handlerAccessor(.oncontextmenu).set, .{});

    pub const oncontextrestored = bridge.accessor(handlerAccessor(.oncontextrestored).get, handlerAccessor(.oncontextrestored).set, .{});

    pub const oncuechange = bridge.accessor(handlerAccessor(.oncuechange).get, handlerAccessor(.oncuechange).set, .{});

    pub const ondblclick = bridge.accessor(handlerAccessor(.ondblclick).get, handlerAccessor(.ondblclick).set, .{});

    pub const ondrag = bridge.accessor(handlerAccessor(.ondrag).get, handlerAccessor(.ondrag).set, .{});

    pub const ondragend = bridge.accessor(handlerAccessor(.ondragend).get, handlerAccessor(.ondragend).set, .{});

    pub const ondragenter = bridge.accessor(handlerAccessor(.ondragenter).get, handlerAccessor(.ondragenter).set, .{});

    pub const ondragleave = bridge.accessor(handlerAccessor(.ondragleave).get, handlerAccessor(.ondragleave).set, .{});

    pub const ondragover = bridge.accessor(handlerAccessor(.ondragover).get, handlerAccessor(.ondragover).set, .{});

    pub const ondragstart = bridge.accessor(handlerAccessor(.ondragstart).get, handlerAccessor(.ondragstart).set, .{});

    pub const ondrop = bridge.accessor(handlerAccessor(.ondrop).get, handlerAccessor(.ondrop).set, .{});

    pub const ondurationchange = bridge.accessor(handlerAccessor(.ondurationchange).get, handlerAccessor(.ondurationchange).set, .{});

    pub const onemptied = bridge.accessor(handlerAccessor(.onemptied).get, handlerAccessor(.onemptied).set, .{});

    pub const onended = bridge.accessor(handlerAccessor(.onended).get, handlerAccessor(.onended).set, .{});

    pub const onerror = bridge.accessor(Window.getOnError, Window.setOnError, .{});

    pub const onfocus = bridge.accessor(Window.getOnFocus, Window.setOnFocus, .{});

    pub const onformdata = bridge.accessor(handlerAccessor(.onformdata).get, handlerAccessor(.onformdata).set, .{});

    pub const oninput = bridge.accessor(handlerAccessor(.oninput).get, handlerAccessor(.oninput).set, .{});

    pub const oninvalid = bridge.accessor(handlerAccessor(.oninvalid).get, handlerAccessor(.oninvalid).set, .{});

    pub const onkeydown = bridge.accessor(handlerAccessor(.onkeydown).get, handlerAccessor(.onkeydown).set, .{});

    pub const onkeypress = bridge.accessor(handlerAccessor(.onkeypress).get, handlerAccessor(.onkeypress).set, .{});

    pub const onkeyup = bridge.accessor(handlerAccessor(.onkeyup).get, handlerAccessor(.onkeyup).set, .{});

    pub const onload = bridge.accessor(Window.getOnLoad, Window.setOnLoad, .{});

    pub const onloadeddata = bridge.accessor(handlerAccessor(.onloadeddata).get, handlerAccessor(.onloadeddata).set, .{});

    pub const onloadedmetadata = bridge.accessor(handlerAccessor(.onloadedmetadata).get, handlerAccessor(.onloadedmetadata).set, .{});

    pub const onloadstart = bridge.accessor(handlerAccessor(.onloadstart).get, handlerAccessor(.onloadstart).set, .{});

    pub const onmousedown = bridge.accessor(handlerAccessor(.onmousedown).get, handlerAccessor(.onmousedown).set, .{});

    pub const onmouseenter = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onmouseleave = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onmousemove = bridge.accessor(handlerAccessor(.onmousemove).get, handlerAccessor(.onmousemove).set, .{});

    pub const onmouseout = bridge.accessor(handlerAccessor(.onmouseout).get, handlerAccessor(.onmouseout).set, .{});

    pub const onmouseover = bridge.accessor(handlerAccessor(.onmouseover).get, handlerAccessor(.onmouseover).set, .{});

    pub const onmouseup = bridge.accessor(handlerAccessor(.onmouseup).get, handlerAccessor(.onmouseup).set, .{});

    pub const onmousewheel = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onpause = bridge.accessor(handlerAccessor(.onpause).get, handlerAccessor(.onpause).set, .{});

    pub const onplay = bridge.accessor(handlerAccessor(.onplay).get, handlerAccessor(.onplay).set, .{});

    pub const onplaying = bridge.accessor(handlerAccessor(.onplaying).get, handlerAccessor(.onplaying).set, .{});

    pub const onprogress = bridge.accessor(handlerAccessor(.onprogress).get, handlerAccessor(.onprogress).set, .{});

    pub const onratechange = bridge.accessor(handlerAccessor(.onratechange).get, handlerAccessor(.onratechange).set, .{});

    pub const onreset = bridge.accessor(handlerAccessor(.onreset).get, handlerAccessor(.onreset).set, .{});

    pub const onresize = bridge.accessor(Window.getOnResize, Window.setOnResize, .{});

    pub const onscroll = bridge.accessor(Window.getOnScroll, Window.setOnScroll, .{});

    pub const onscrollend = bridge.accessor(handlerAccessor(.onscrollend).get, handlerAccessor(.onscrollend).set, .{});

    pub const onsecuritypolicyviolation = bridge.accessor(handlerAccessor(.onsecuritypolicyviolation).get, handlerAccessor(.onsecuritypolicyviolation).set, .{});

    pub const onseeked = bridge.accessor(handlerAccessor(.onseeked).get, handlerAccessor(.onseeked).set, .{});

    pub const onseeking = bridge.accessor(handlerAccessor(.onseeking).get, handlerAccessor(.onseeking).set, .{});

    pub const onselect = bridge.accessor(handlerAccessor(.onselect).get, handlerAccessor(.onselect).set, .{});

    pub const onslotchange = bridge.accessor(handlerAccessor(.onslotchange).get, handlerAccessor(.onslotchange).set, .{});

    pub const onstalled = bridge.accessor(handlerAccessor(.onstalled).get, handlerAccessor(.onstalled).set, .{});

    pub const onsubmit = bridge.accessor(handlerAccessor(.onsubmit).get, handlerAccessor(.onsubmit).set, .{});

    pub const onsuspend = bridge.accessor(handlerAccessor(.onsuspend).get, handlerAccessor(.onsuspend).set, .{});

    pub const ontimeupdate = bridge.accessor(handlerAccessor(.ontimeupdate).get, handlerAccessor(.ontimeupdate).set, .{});

    pub const ontoggle = bridge.accessor(handlerAccessor(.ontoggle).get, handlerAccessor(.ontoggle).set, .{});

    pub const onvolumechange = bridge.accessor(handlerAccessor(.onvolumechange).get, handlerAccessor(.onvolumechange).set, .{});

    pub const onwaiting = bridge.accessor(handlerAccessor(.onwaiting).get, handlerAccessor(.onwaiting).set, .{});

    pub const onwebkitanimationend = bridge.accessor(handlerAccessor(.onwebkitanimationend).get, handlerAccessor(.onwebkitanimationend).set, .{});

    pub const onwebkitanimationiteration = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onwebkitanimationstart = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onwebkittransitionend = bridge.accessor(handlerAccessor(.onwebkittransitionend).get, handlerAccessor(.onwebkittransitionend).set, .{});
    // This profile reports touch points, so the handlers exist on Window.

    pub const onwheel = bridge.accessor(handlerAccessor(.onwheel).get, handlerAccessor(.onwheel).set, .{});

    pub const onauxclick = bridge.accessor(handlerAccessor(.onauxclick).get, handlerAccessor(.onauxclick).set, .{});

    pub const ongotpointercapture = bridge.accessor(handlerAccessor(.ongotpointercapture).get, handlerAccessor(.ongotpointercapture).set, .{});

    pub const onlostpointercapture = bridge.accessor(handlerAccessor(.onlostpointercapture).get, handlerAccessor(.onlostpointercapture).set, .{});

    pub const onpointerdown = bridge.accessor(handlerAccessor(.onpointerdown).get, handlerAccessor(.onpointerdown).set, .{});

    pub const onpointermove = bridge.accessor(handlerAccessor(.onpointermove).get, handlerAccessor(.onpointermove).set, .{});

    pub const onpointerup = bridge.accessor(handlerAccessor(.onpointerup).get, handlerAccessor(.onpointerup).set, .{});

    pub const onpointercancel = bridge.accessor(handlerAccessor(.onpointercancel).get, handlerAccessor(.onpointercancel).set, .{});

    pub const onpointerover = bridge.accessor(handlerAccessor(.onpointerover).get, handlerAccessor(.onpointerover).set, .{});

    pub const onpointerout = bridge.accessor(handlerAccessor(.onpointerout).get, handlerAccessor(.onpointerout).set, .{});

    pub const onpointerenter = bridge.accessor(handlerAccessor(.onpointerenter).get, handlerAccessor(.onpointerenter).set, .{});

    pub const onpointerleave = bridge.accessor(handlerAccessor(.onpointerleave).get, handlerAccessor(.onpointerleave).set, .{});

    pub const onselectstart = bridge.accessor(handlerAccessor(.onselectstart).get, handlerAccessor(.onselectstart).set, .{});

    pub const onselectionchange = bridge.accessor(handlerAccessor(.onselectionchange).get, handlerAccessor(.onselectionchange).set, .{});

    pub const onanimationcancel = bridge.accessor(handlerAccessor(.onanimationcancel).get, handlerAccessor(.onanimationcancel).set, .{});

    pub const onanimationend = bridge.accessor(handlerAccessor(.onanimationend).get, handlerAccessor(.onanimationend).set, .{});

    pub const onanimationiteration = bridge.accessor(handlerAccessor(.onanimationiteration).get, handlerAccessor(.onanimationiteration).set, .{});

    pub const onanimationstart = bridge.accessor(handlerAccessor(.onanimationstart).get, handlerAccessor(.onanimationstart).set, .{});

    pub const ontransitionrun = bridge.accessor(handlerAccessor(.ontransitionrun).get, handlerAccessor(.ontransitionrun).set, .{});

    pub const ontransitionstart = bridge.accessor(handlerAccessor(.ontransitionstart).get, handlerAccessor(.ontransitionstart).set, .{});

    pub const ontransitionend = bridge.accessor(handlerAccessor(.ontransitionend).get, handlerAccessor(.ontransitionend).set, .{});

    pub const ontransitioncancel = bridge.accessor(handlerAccessor(.ontransitioncancel).get, handlerAccessor(.ontransitioncancel).set, .{});

    pub const onbeforexrselect = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onafterprint = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onbeforeprint = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onbeforeunload = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onhashchange = bridge.accessor(Window.getOnHashChange, Window.setOnHashChange, .{});

    pub const onlanguagechange = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onmessage = bridge.accessor(Window.getOnMessage, Window.setOnMessage, .{});

    pub const onmessageerror = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onoffline = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const ononline = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onpagehide = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onpageshow = bridge.accessor(Window.getOnPageShow, Window.setOnPageShow, .{});

    pub const onpopstate = bridge.accessor(Window.getOnPopState, Window.setOnPopState, .{});

    pub const onrejectionhandled = bridge.accessor(Window.getOnRejectionHandled, Window.setOnRejectionHandled, .{});

    pub const onstorage = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onunhandledrejection = bridge.accessor(Window.getOnUnhandledRejection, Window.setOnUnhandledRejection, .{});

    pub const onunload = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const isSecureContext = bridge.accessor(Window.getIsSecureContext, null, .{});

    pub const crossOriginIsolated = bridge.accessor(Window.getCrossOriginIsolated, null, .{});

    pub const scheduler = bridge.accessor(Window.getScheduler, null, .{});

    pub const performance = bridge.accessor(Window.getPerformance, Window.setPerformance, .{});

    pub const trustedTypes = bridge.accessor(Window.getTrustedTypes, null, .{});

    pub const crypto = bridge.accessor(Window.getCrypto, null, .{});

    pub const indexedDB = bridge.accessor(Window.getIndexedDB, null, .{});

    pub const localStorage = bridge.accessor(Window.getLocalStorage, null, .{});

    pub const sessionStorage = bridge.accessor(Window.getSessionStorage, null, .{});

    pub const alert = bridge.function(struct {
        fn alert(_: *const Window, message: ?[]const u8, frame: *Frame) void {
            var response: Notification.DialogResponse = .{};
            frame._session.notification.dispatch(.javascript_dialog_opening, &.{
                .url = frame.url,
                .message = message orelse "",
                .dialog_type = "alert",
                .response = &response,
            });
            // Return value is void; we still pop a pre-armed response so the
            // CDP client's pre-arm doesn't leak across to the next dialog.
        }
    }.alert, .{});

    pub const atob = bridge.function(Window.atob, .{});

    pub const blur = bridge.function(Window.blur, .{});

    pub const btoa = bridge.function(Window.btoa, .{});

    pub const cancelAnimationFrame = bridge.function(Window.cancelAnimationFrame, .{});

    pub const cancelIdleCallback = bridge.function(Window.cancelIdleCallback, .{});

    pub const captureEvents = bridge.function(Window.chromePresence, .{});

    pub const clearInterval = bridge.function(Window.clearInterval, .{});

    pub const clearTimeout = bridge.function(Window.clearTimeout, .{});

    pub const close = bridge.function(Window.close, .{});

    pub const confirm = bridge.function(struct {
        fn confirm(_: *const Window, message: ?[]const u8, frame: *Frame) bool {
            var response: Notification.DialogResponse = .{};
            frame._session.notification.dispatch(.javascript_dialog_opening, &.{
                .url = frame.url,
                .message = message orelse "",
                .dialog_type = "confirm",
                .response = &response,
            });
            return response.accept;
        }
    }.confirm, .{});

    pub const createImageBitmap = bridge.function(Window.createImageBitmap, .{});

    pub const fetch = bridge.function(Window.fetch, .{});

    pub const find = bridge.function(Window.chromePresence, .{});

    pub const focus = bridge.function(Window.focus, .{});

    pub const getComputedStyle = bridge.function(Window.getComputedStyle, .{});

    pub const getSelection = bridge.function(Window.getSelection, .{});

    pub const matchMedia = bridge.function(Window.matchMedia, .{});

    pub const moveBy = bridge.function(Window.moveBy, .{});

    pub const moveTo = bridge.function(Window.moveTo, .{});

    pub const open = bridge.function(Window.open, .{});

    pub const postMessage = bridge.function(Window.postMessage, .{});

    pub const print = bridge.function(Window.print, .{});

    pub const prompt = bridge.function(struct {
        fn prompt(_: *const Window, message: ?[]const u8, default_text: ?[]const u8, frame: *Frame) ?[]const u8 {
            var response: Notification.DialogResponse = .{};
            frame._session.notification.dispatch(.javascript_dialog_opening, &.{
                .url = frame.url,
                .message = message orelse "",
                .dialog_type = "prompt",
                .response = &response,
            });
            if (!response.accept) return null;
            // Pre-armed promptText wins when present. Otherwise fall back to
            // the dialog's defaultText (second arg to window.prompt) — Chrome's
            // accept-without-typing behavior. If both are absent, return ""
            // per CDP spec
            // (https://chromedevtools.github.io/devtools-protocol/tot/Page/#method-handleJavaScriptDialog).
            return response.prompt_text orelse default_text orelse "";
        }
    }.prompt, .{});

    pub const queueMicrotask = bridge.function(Window.queueMicrotask, .{});

    pub const releaseEvents = bridge.function(Window.chromePresence, .{});

    pub const reportError = bridge.function(Window.reportError, .{});

    pub const requestAnimationFrame = bridge.function(Window.requestAnimationFrame, .{});

    pub const requestIdleCallback = bridge.function(Window.requestIdleCallback, .{});

    pub const resizeBy = bridge.function(Window.resizeBy, .{});

    pub const resizeTo = bridge.function(Window.resizeTo, .{});

    pub const scroll = bridge.function(Window.scrollTo, .{});

    pub const scrollBy = bridge.function(Window.scrollBy, .{});

    pub const scrollTo = bridge.function(Window.scrollTo, .{});

    pub const setInterval = bridge.function(Window.setInterval, .{});

    pub const setTimeout = bridge.function(Window.setTimeout, .{});

    pub const stop = bridge.function(Window.stop, .{});

    pub const structuredClone = bridge.function(Window.structuredClone, .{});

    pub const webkitCancelAnimationFrame = bridge.function(Window.chromePresence, .{});

    pub const webkitRequestAnimationFrame = bridge.function(Window.chromePresence, .{});

    pub const chrome = bridge.accessor(Window.getChrome, null, .{ .null_as_undefined = true });

    pub const crashReport = bridge.function(Window.chromePresence, .{});

    pub const caches = bridge.accessor(Window.getCaches, null, .{ .null_as_undefined = true });
    pub const cookieStore = bridge.accessor(Window.getCookieStore, null, .{});

    pub const ondevicemotion = bridge.accessor(handlerAccessor(.ondevicemotion).get, handlerAccessor(.ondevicemotion).set, .{});

    pub const ondeviceorientation = bridge.accessor(handlerAccessor(.ondeviceorientation).get, handlerAccessor(.ondeviceorientation).set, .{});

    pub const ondeviceorientationabsolute = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onpointerrawupdate = bridge.accessor(handlerAccessor(.onpointerrawupdate).get, handlerAccessor(.onpointerrawupdate).set, .{});

    pub const documentPictureInPicture = bridge.accessor(Window.getDocumentPictureInPicture, null, .{});

    pub const fetchLater = bridge.function(Window.chromePresence, .{});

    pub const getScreenDetails = bridge.function(Window.chromePresence, .{});

    pub const queryLocalFonts = bridge.function(Window.chromePresence, .{});

    pub const showDirectoryPicker = bridge.function(Window.chromePresence, .{});

    pub const showOpenFilePicker = bridge.function(Window.chromePresence, .{});

    pub const showSaveFilePicker = bridge.function(Window.chromePresence, .{});

    pub const originAgentCluster = bridge.accessor(Window.getOriginAgentCluster, null, .{});

    pub const viewport = bridge.accessor(Window.chromeNull, null, .{});

    pub const onpageswap = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const credentialless = bridge.accessor(Window.getCredentialless, null, .{});

    pub const fence = bridge.accessor(Window.chromeNull, null, .{});

    pub const launchQueue = bridge.accessor(Window.getLaunchQueue, null, .{});

    pub const speechSynthesis = bridge.accessor(Window.getSpeechSynthesis, null, .{});

    pub const onscrollsnapchange = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const onscrollsnapchanging = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const ongamepadconnected = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const ongamepaddisconnected = bridge.accessor(Window.chromeHandlerGet, Window.chromeHandlerSet, .{});

    pub const webkitRequestFileSystem = bridge.function(Window.webkitRequestFileSystem, .{});

    pub const webkitResolveLocalFileSystemURL = bridge.function(Window.webkitResolveLocalFileSystemURL, .{});

    pub const TEMPORARY = bridge.accessor(Window.getTemporary, null, .{});

    pub const PERSISTENT = bridge.accessor(Window.getPersistent, null, .{});

    pub const console = bridge.accessor(Window.getConsole, Window.setConsole, .{ .enumerable = false });

    pub const offscreenBuffering = bridge.accessor(Window.getOffscreenBuffering, null, .{ .enumerable = false });

    pub const defaultStatus = bridge.accessor(Window.getDefaultStatus, null, .{ .enumerable = false });

    pub const defaultstatus = bridge.accessor(Window.getDefaultStatus, null, .{ .enumerable = false });

    pub const CSS = bridge.accessor(Window.getCSS, null, .{ .enumerable = false });

    pub const setImmediate = bridge.function(Window.setImmediate, .{ .enumerable = false });

    pub const clearImmediate = bridge.function(Window.clearImmediate, .{ .enumerable = false });

    pub const index = bridge.indexed(Window.getFrame, null, .{ .null_as_undefined = true });

    pub const ontouchstart = bridge.accessor(handlerAccessor(.ontouchstart).get, handlerAccessor(.ontouchstart).set, .{ .enumerable = false });

    pub const ontouchmove = bridge.accessor(handlerAccessor(.ontouchmove).get, handlerAccessor(.ontouchmove).set, .{ .enumerable = false });

    pub const ontouchend = bridge.accessor(handlerAccessor(.ontouchend).get, handlerAccessor(.ontouchend).set, .{ .enumerable = false });

    pub const ontouchcancel = bridge.accessor(handlerAccessor(.ontouchcancel).get, handlerAccessor(.ontouchcancel).set, .{ .enumerable = false });

    // [Replaceable] (CSSOM-View): the getter reads the page's runtime viewport
    // (overridable via Emulation.setDeviceMetricsOverride); the setter overwrites
    // the attribute rather than throwing.

    pub const webdriver = bridge.accessor(Window.getWebDriver, null, .{ .wpt_only = true, .enumerable = false });

    fn handlerAccessor(comptime handler: @import("global_event_handlers.zig").Handler) type {
        return struct {
            pub fn get(win: *Window) ?js.Function.Global {
                return win._frame._event_target_attr_listeners.get(.{ .target = win.asEventTarget(), .handler = handler });
            }

            pub fn set(win: *Window, setter: ?Window.FunctionSetter) !void {
                if (getFunctionFromSetter(setter)) |cb| {
                    try win._frame._event_target_attr_listeners.put(win._frame.arena, .{ .target = win.asEventTarget(), .handler = handler }, cb);
                } else {
                    _ = win._frame._event_target_attr_listeners.remove(.{ .target = win.asEventTarget(), .handler = handler });
                }
            }
        };
    }
};

const SpeechSynthesisVoice = struct {
    _name: []const u8,
    _lang: []const u8,
    _default: bool = false,
    _local: bool = true,

    pub fn getVoiceURI(self: *const SpeechSynthesisVoice) []const u8 {
        return self._name;
    }
    pub fn getName(self: *const SpeechSynthesisVoice) []const u8 {
        return self._name;
    }
    pub fn getLang(self: *const SpeechSynthesisVoice) []const u8 {
        return self._lang;
    }
    pub fn getLocalService(self: *const SpeechSynthesisVoice) bool {
        return self._local;
    }
    pub fn getDefault(self: *const SpeechSynthesisVoice) bool {
        return self._default;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SpeechSynthesisVoice);
        pub const Meta = struct {
            pub const name = "SpeechSynthesisVoice";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const voiceURI = bridge.accessor(SpeechSynthesisVoice.getVoiceURI, null, .{});
        pub const name = bridge.accessor(SpeechSynthesisVoice.getName, null, .{});
        pub const lang = bridge.accessor(SpeechSynthesisVoice.getLang, null, .{});
        pub const localService = bridge.accessor(SpeechSynthesisVoice.getLocalService, null, .{});
        pub const default = bridge.accessor(SpeechSynthesisVoice.getDefault, null, .{});
    };
};

const SpeechSynthesis = struct {
    _pad: bool = false,
    _voices: ?[22]*SpeechSynthesisVoice = null,

    pub fn getVoices(self: *SpeechSynthesis, exec: *Execution) ![]const *SpeechSynthesisVoice {
        if (self._voices == null) {
            const Spec = struct { lang: []const u8, name: []const u8, default: bool = false, local: bool = false };
            const specs = [_]Spec{
                .{ .lang = "zh-CN", .name = "Microsoft Huihui - Chinese (Simplified, PRC)", .default = true, .local = true },
                .{ .lang = "zh-CN", .name = "Microsoft Kangkang - Chinese (Simplified, PRC)", .local = true },
                .{ .lang = "zh-CN", .name = "Microsoft Yaoyao - Chinese (Simplified, PRC)", .local = true },
                .{ .lang = "de-DE", .name = "Google Deutsch" },
                .{ .lang = "en-US", .name = "Google US English" },
                .{ .lang = "en-GB", .name = "Google UK English Female" },
                .{ .lang = "en-GB", .name = "Google UK English Male" },
                .{ .lang = "es-ES", .name = "Google español" },
                .{ .lang = "es-US", .name = "Google español de Estados Unidos" },
                .{ .lang = "fr-FR", .name = "Google français" },
                .{ .lang = "hi-IN", .name = "Google हिन्दी" },
                .{ .lang = "id-ID", .name = "Google Bahasa Indonesia" },
                .{ .lang = "it-IT", .name = "Google italiano" },
                .{ .lang = "ja-JP", .name = "Google 日本語" },
                .{ .lang = "ko-KR", .name = "Google 한국의" },
                .{ .lang = "nl-NL", .name = "Google Nederlands" },
                .{ .lang = "pl-PL", .name = "Google polski" },
                .{ .lang = "pt-BR", .name = "Google português do Brasil" },
                .{ .lang = "ru-RU", .name = "Google русский" },
                .{ .lang = "zh-CN", .name = "Google 普通话（中国大陆）" },
                .{ .lang = "zh-HK", .name = "Google 粤語（香港）" },
                .{ .lang = "zh-TW", .name = "Google 國語（臺灣）" },
            };
            var list: [22]*SpeechSynthesisVoice = undefined;
            for (specs, 0..) |spec, i| {
                list[i] = try exec._factory.create(SpeechSynthesisVoice{
                    ._name = spec.name,
                    ._lang = spec.lang,
                    ._default = spec.default,
                    ._local = spec.local,
                });
            }
            self._voices = list;
        }
        if (self._voices) |*list| {
            const voices: []const *SpeechSynthesisVoice = list;
            return voices;
        }
        return &.{};
    }

    pub fn getSpeaking(_: *const SpeechSynthesis) bool {
        return false;
    }
    pub fn getPending(_: *const SpeechSynthesis) bool {
        return false;
    }
    pub fn getPaused(_: *const SpeechSynthesis) bool {
        return false;
    }
    pub fn cancel(_: *SpeechSynthesis) void {}
    pub fn pause(_: *SpeechSynthesis) void {}
    pub fn resumePlayback(_: *SpeechSynthesis) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SpeechSynthesis);
        pub const Meta = struct {
            pub const name = "SpeechSynthesis";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const getVoices = bridge.function(SpeechSynthesis.getVoices, .{});
        pub const speaking = bridge.accessor(SpeechSynthesis.getSpeaking, null, .{});
        pub const pending = bridge.accessor(SpeechSynthesis.getPending, null, .{});
        pub const paused = bridge.accessor(SpeechSynthesis.getPaused, null, .{});
        pub const cancel = bridge.function(SpeechSynthesis.cancel, .{});
        pub const pause = bridge.function(SpeechSynthesis.pause, .{});
        pub const @"resume" = bridge.function(SpeechSynthesis.resumePlayback, .{});
    };
};

const LaunchQueue = struct {
    _pad: bool = false,

    pub fn setConsumer(_: *LaunchQueue, _: ?js.Function.Global) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(LaunchQueue);
        pub const Meta = struct {
            pub const name = "LaunchQueue";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const hide_global = true;
        };
        pub const setConsumer = bridge.function(LaunchQueue.setConsumer, .{});
    };
};

const Chrome = struct {
    _pad: bool = false,
    _app: ChromeApp = .{},

    pub fn getApp(self: *Chrome) *ChromeApp {
        return &self._app;
    }

    pub fn csi(_: *const Chrome, frame: *Frame) ChromeCsi {
        const now = frame.window._performance.now();
        const origin = frame.window._performance.getTimeOrigin();
        return .{
            .startE = origin,
            .onloadT = origin + now,
            .pageT = now,
            .tran = 15,
        };
    }

    pub fn loadTimes(_: *const Chrome, frame: *Frame) ChromeLoadTimes {
        const origin_ms = frame.window._performance.getTimeOrigin();
        const now = frame.window._performance.now();
        const sec = origin_ms / 1000.0;
        const loaded = sec + now / 1000.0;
        return .{
            .requestTime = sec,
            .startLoadTime = sec,
            .commitLoadTime = sec,
            .finishDocumentLoadTime = loaded,
            .finishLoadTime = loaded,
            .firstPaintTime = loaded,
            .firstPaintAfterLoadTime = 0,
            .navigationType = "Other",
            // Chrome sets this for HTTP/2 as well as the old SPDY. A false
            // value next to connectionInfo "h2" is a bot check.
            .wasFetchedViaSpdy = true,
            .wasNpnNegotiated = true,
            .npnNegotiatedProtocol = "h2",
            .wasAlternateProtocolAvailable = false,
            .connectionInfo = "h2",
        };
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Chrome);
        pub const Meta = struct {
            pub const name = "Chrome";
            pub const class_string = "Object";
            pub const hide_global = true;
            // A normal page has app, csi and loadTimes as own properties.
            // `runtime` stays absent; `'runtime' in chrome` is false there.
            pub const own_properties = true;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const app = bridge.accessor(Chrome.getApp, null, .{});
        // Chrome 153 prints these with an empty name: `function () { [native code] }`.
        pub const csi = bridge.function(Chrome.csi, .{ .anonymous = true });
        pub const loadTimes = bridge.function(Chrome.loadTimes, .{ .anonymous = true });
    };
};

const ChromeRuntime = struct {
    _pad: bool = false,

    pub fn getId(_: *const ChromeRuntime) ?[]const u8 {
        return null;
    }

    pub fn connect(_: *const ChromeRuntime, _: ?js.Value, exec: *Execution) !*ChromePort {
        return exec._factory.create(ChromePort{});
    }

    pub fn sendMessage(_: *const ChromeRuntime, _: ?js.Value) void {}

    pub fn getOnConnect(_: *ChromeRuntime, exec: *Execution) !*ChromeEvent {
        return exec._factory.create(ChromeEvent{});
    }
    pub fn getOnMessage(_: *ChromeRuntime, exec: *Execution) !*ChromeEvent {
        return exec._factory.create(ChromeEvent{});
    }
    pub fn getOnConnectExternal(_: *ChromeRuntime, exec: *Execution) !*ChromeEvent {
        return exec._factory.create(ChromeEvent{});
    }
    pub fn getOnMessageExternal(_: *ChromeRuntime, exec: *Execution) !*ChromeEvent {
        return exec._factory.create(ChromeEvent{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ChromeRuntime);
        pub const Meta = struct {
            pub const name = "ChromeRuntime";
            pub const class_string = "Object";
            pub const hide_global = true;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const id = bridge.accessor(ChromeRuntime.getId, null, .{ .null_as_undefined = true });
        pub const connect = bridge.function(ChromeRuntime.connect, .{});
        pub const sendMessage = bridge.function(ChromeRuntime.sendMessage, .{});
        pub const onConnect = bridge.accessor(ChromeRuntime.getOnConnect, null, .{});
        pub const onMessage = bridge.accessor(ChromeRuntime.getOnMessage, null, .{});
        pub const onConnectExternal = bridge.accessor(ChromeRuntime.getOnConnectExternal, null, .{});
        pub const onMessageExternal = bridge.accessor(ChromeRuntime.getOnMessageExternal, null, .{});
    };
};

const ChromeEvent = struct {
    _pad: bool = false,

    pub fn addListener(_: *ChromeEvent, _: js.Value) void {}
    pub fn removeListener(_: *ChromeEvent, _: js.Value) void {}
    pub fn hasListener(_: *ChromeEvent, _: js.Value) bool {
        return false;
    }
    pub fn hasListeners(_: *ChromeEvent) bool {
        return false;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ChromeEvent);
        pub const Meta = struct {
            pub const name = "ChromeEvent";
            pub const class_string = "Object";
            pub const hide_global = true;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const own_properties = true;
        };
        pub const addListener = bridge.function(ChromeEvent.addListener, .{});
        pub const removeListener = bridge.function(ChromeEvent.removeListener, .{});
        pub const hasListener = bridge.function(ChromeEvent.hasListener, .{});
        pub const hasListeners = bridge.function(ChromeEvent.hasListeners, .{});
    };
};

const ChromePort = struct {
    _pad: bool = false,

    pub fn postMessage(_: *ChromePort, _: js.Value) void {}
    pub fn disconnect(_: *ChromePort) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ChromePort);
        pub const Meta = struct {
            pub const name = "ChromePort";
            pub const class_string = "Object";
            pub const hide_global = true;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const postMessage = bridge.function(ChromePort.postMessage, .{});
        pub const disconnect = bridge.function(ChromePort.disconnect, .{});
    };
};

const ChromeApp = struct {
    _pad: bool = false,

    pub fn getDetails(_: *const ChromeApp) ?[]const u8 {
        return null;
    }
    pub fn getIsInstalled(_: *const ChromeApp) bool {
        return false;
    }
    pub fn runningState(_: *const ChromeApp) []const u8 {
        return "cannot_run";
    }
    pub fn getInstallState(_: *const ChromeApp) ChromeInstallState {
        return .{};
    }
    pub fn getRunningStateEnum(_: *const ChromeApp) ChromeRunningState {
        return .{};
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ChromeApp);
        pub const Meta = struct {
            pub const name = "ChromeApp";
            pub const class_string = "Object";
            pub const hide_global = true;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const own_properties = true;
        };
        pub const isInstalled = bridge.property(false, .{ .template = false });
        pub const getDetails = bridge.function(ChromeApp.getDetails, .{});
        pub const getIsInstalled = bridge.function(ChromeApp.getIsInstalled, .{});
        pub const runningState = bridge.function(ChromeApp.runningState, .{});
        pub const InstallState = bridge.accessor(ChromeApp.getInstallState, null, .{});
        pub const RunningState = bridge.accessor(ChromeApp.getRunningStateEnum, null, .{});
    };
};

const ChromeInstallState = struct {
    pub const js_as_object = true;
    DISABLED: []const u8 = "disabled",
    INSTALLED: []const u8 = "installed",
    NOT_INSTALLED: []const u8 = "not_installed",
};

const ChromeRunningState = struct {
    pub const js_as_object = true;
    CANNOT_RUN: []const u8 = "cannot_run",
    READY_TO_RUN: []const u8 = "ready_to_run",
    RUNNING: []const u8 = "running",
};

const Path2D = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*Path2D {
        return exec._factory.create(Path2D{});
    }

    pub fn addPath(_: *Path2D) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Path2D);
        pub const Meta = struct {
            pub const name = "Path2D";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const constructor = bridge.constructor(Path2D.constructor, .{});
        pub const addPath = bridge.function(Path2D.addPath, .{});
    };
};

const AudioTrackList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*AudioTrackList {
        return exec._factory.create(AudioTrackList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioTrackList);
        pub const Meta = struct {
            pub const name = "AudioTrackList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const SourceBuffer = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*SourceBuffer {
        return exec._factory.create(SourceBuffer{});
    }

    pub fn changeType(_: *SourceBuffer, _: []const u8) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SourceBuffer);
        pub const Meta = struct {
            pub const name = "SourceBuffer";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const changeType = bridge.function(SourceBuffer.changeType, .{});
    };
};

const SourceBufferList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*SourceBufferList {
        return exec._factory.create(SourceBufferList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SourceBufferList);
        pub const Meta = struct {
            pub const name = "SourceBufferList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const TextTrackList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*TextTrackList {
        return exec._factory.create(TextTrackList{});
    }

    pub fn getTrackById(_: *TextTrackList, _: []const u8) ?u32 {
        return null;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(TextTrackList);
        pub const Meta = struct {
            pub const name = "TextTrackList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const getTrackById = bridge.function(TextTrackList.getTrackById, .{});
    };
};

const TextTrackCueList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*TextTrackCueList {
        return exec._factory.create(TextTrackCueList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(TextTrackCueList);
        pub const Meta = struct {
            pub const name = "TextTrackCueList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const MediaList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*MediaList {
        return exec._factory.create(MediaList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaList);
        pub const Meta = struct {
            pub const name = "MediaList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const DOMRectList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*DOMRectList {
        return exec._factory.create(DOMRectList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(DOMRectList);
        pub const Meta = struct {
            pub const name = "DOMRectList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const SVGLengthList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*SVGLengthList {
        return exec._factory.create(SVGLengthList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SVGLengthList);
        pub const Meta = struct {
            pub const name = "SVGLengthList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const SVGNumberList = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*SVGNumberList {
        return exec._factory.create(SVGNumberList{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SVGNumberList);
        pub const Meta = struct {
            pub const name = "SVGNumberList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const SpeechSynthesisUtterance = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*SpeechSynthesisUtterance {
        return exec._factory.create(SpeechSynthesisUtterance{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(SpeechSynthesisUtterance);
        pub const Meta = struct {
            pub const name = "SpeechSynthesisUtterance";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const PerformancePaintTiming = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*PerformancePaintTiming {
        return exec._factory.create(PerformancePaintTiming{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(PerformancePaintTiming);
        pub const Meta = struct {
            pub const name = "PerformancePaintTiming";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const MediaEncryptedEvent = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*MediaEncryptedEvent {
        return exec._factory.create(MediaEncryptedEvent{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaEncryptedEvent);
        pub const Meta = struct {
            pub const name = "MediaEncryptedEvent";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const BeforeInstallPromptEvent = struct {
    _pad: bool = false,

    pub fn constructor(exec: *Execution) !*BeforeInstallPromptEvent {
        return exec._factory.create(BeforeInstallPromptEvent{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(BeforeInstallPromptEvent);
        pub const Meta = struct {
            pub const name = "BeforeInstallPromptEvent";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const BarProp = struct {
    _pad: bool = false,

    pub fn getVisible(_: *const BarProp) bool {
        return true;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(BarProp);
        pub const Meta = struct {
            pub const name = "BarProp";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const visible = bridge.accessor(BarProp.getVisible, null, .{});
    };
};

const StyleMedia = struct {
    _pad: bool = false,

    pub fn getType(_: *const StyleMedia) []const u8 {
        return "screen";
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(StyleMedia);
        pub const Meta = struct {
            pub const name = "StyleMedia";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const @"type" = bridge.accessor(StyleMedia.getType, null, .{});
    };
};

const External = struct {
    _pad: bool = false,

    pub fn AddSearchProvider(_: *External) void {}
    pub fn IsSearchProviderInstalled(_: *External) u32 {
        return 0;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(External);
        pub const Meta = struct {
            pub const name = "External";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const AddSearchProvider = bridge.function(External.AddSearchProvider, .{});
        pub const IsSearchProviderInstalled = bridge.function(External.IsSearchProviderInstalled, .{});
    };
};

const ChromeCsi = struct {
    pub const js_as_object = true;
    startE: f64 = 0,
    onloadT: f64 = 0,
    pageT: f64 = 0,
    tran: u32 = 15,
};

const ChromeLoadTimes = struct {
    pub const js_as_object = true;
    requestTime: f64 = 0,
    startLoadTime: f64 = 0,
    commitLoadTime: f64 = 0,
    finishDocumentLoadTime: f64 = 0,
    finishLoadTime: f64 = 0,
    firstPaintTime: f64 = 0,
    firstPaintAfterLoadTime: f64 = 0,
    navigationType: []const u8 = "Other",
    wasFetchedViaSpdy: bool = false,
    wasNpnNegotiated: bool = true,
    npnNegotiatedProtocol: []const u8 = "h2",
    wasAlternateProtocolAvailable: bool = false,
    connectionInfo: []const u8 = "h2",
};

const CrossOriginWindow = struct {
    window: *Window,

    pub fn postMessage(self: *CrossOriginWindow, message: js.Value, target: ?js.Value, transfer: ?[]const *MessagePort, frame: *Frame) !void {
        return self.window.postMessage(message, target, transfer, frame);
    }

    pub fn getTop(self: *CrossOriginWindow, frame: *Frame) Access {
        return self.window.getTop(frame);
    }

    pub fn getParent(self: *CrossOriginWindow, frame: *Frame) Access {
        return self.window.getParent(frame);
    }

    pub fn getFramesLength(self: *const CrossOriginWindow) u32 {
        return self.window.getFramesLength();
    }

    pub fn getWindow(self: *CrossOriginWindow, frame: *Frame) Access {
        return Access.init(frame.window, self.window);
    }

    pub fn getOpener(self: *CrossOriginWindow, frame: *Frame) ?Access {
        return self.window.getOpener(frame);
    }

    pub fn getClosed(self: *const CrossOriginWindow) bool {
        return self.window.getClosed();
    }

    pub fn close(self: *CrossOriginWindow) void {
        self.window.close();
    }

    pub fn focus(self: *CrossOriginWindow) void {
        self.window.focus();
    }

    pub fn blur(self: *CrossOriginWindow) void {
        self.window.blur();
    }

    pub fn getLocation(self: *const CrossOriginWindow) *CrossOriginLocation {
        return &self.window._cross_origin_location;
    }

    // `otherWindow.location = url` navigates that window. The URL is resolved
    // against the caller, which is the script that performed the assignment.
    pub fn setLocation(self: *CrossOriginWindow, url: [:0]const u8, frame: *Frame) !void {
        return CrossOriginLocation.schedule(self.window._frame, url, frame, false);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(CrossOriginWindow);

        pub const Meta = struct {
            pub const name = "CrossOriginWindow";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const postMessage = bridge.function(CrossOriginWindow.postMessage, .{});
        pub const close = bridge.function(CrossOriginWindow.close, .{});
        pub const focus = bridge.function(CrossOriginWindow.focus, .{});
        pub const blur = bridge.function(CrossOriginWindow.blur, .{});
        pub const location = bridge.accessor(CrossOriginWindow.getLocation, CrossOriginWindow.setLocation, .{});
        pub const window = bridge.accessor(CrossOriginWindow.getWindow, null, .{});
        pub const self = bridge.accessor(CrossOriginWindow.getWindow, null, .{});
        pub const frames = bridge.accessor(CrossOriginWindow.getWindow, null, .{});
        pub const top = bridge.accessor(CrossOriginWindow.getTop, null, .{});
        pub const parent = bridge.accessor(CrossOriginWindow.getParent, null, .{});
        pub const opener = bridge.accessor(CrossOriginWindow.getOpener, null, .{});
        pub const closed = bridge.accessor(CrossOriginWindow.getClosed, null, .{});
        pub const length = bridge.accessor(CrossOriginWindow.getFramesLength, null, .{});
    };
};

// Cross-origin Location: assigning href / assign / replace navigates the
// target window (OAuth sets `top.location.href`). Reading the URL throws.
const CrossOriginLocation = struct {
    window: *Window,

    fn deny(_: *const CrossOriginLocation) ![]const u8 {
        return error.SecurityError;
    }

    fn schedule(target: *Frame, url: [:0]const u8, caller: *Frame, replace_nav: bool) !void {
        var start: usize = 0;
        while (start < url.len and (url[start] == ' ' or url[start] == '\t' or url[start] == '\n' or url[start] == '\r')) start += 1;
        if (std.ascii.startsWithIgnoreCase(url[start..], "javascript:")) return error.SecurityError;
        if (caller.sandboxDeniesTopNavigation(target)) return error.SecurityError;
        return caller.scheduleNavigation(url, .{
            .reason = .script,
            .kind = if (replace_nav) .{ .replace = null } else .{ .push = null },
        }, .{ .script = target });
    }

    pub fn setHref(self: *const CrossOriginLocation, url: [:0]const u8, frame: *Frame) !void {
        return schedule(self.window._frame, url, frame, false);
    }

    pub fn assign(self: *const CrossOriginLocation, url: [:0]const u8, frame: *Frame) !void {
        return schedule(self.window._frame, url, frame, false);
    }

    pub fn replace(self: *const CrossOriginLocation, url: [:0]const u8, frame: *Frame) !void {
        return schedule(self.window._frame, url, frame, true);
    }

    pub fn setHash(self: *const CrossOriginLocation, hash: []const u8, caller: *Frame) !void {
        const target = self.window._frame;
        const old_url = target.url;
        const base_end = std.mem.indexOfScalar(u8, old_url, '#') orelse old_url.len;
        const old_fragment = old_url[base_end..];
        const normalized_hash: []const u8 = if (hash.len == 0)
            ""
        else if (hash[0] == '#')
            hash
        else
            try std.fmt.allocPrint(caller.local_arena, "#{s}", .{hash});
        if (std.mem.eql(u8, old_fragment, normalized_hash)) return;
        const target_url = if (normalized_hash.len == 0)
            old_url[0..base_end]
        else
            try std.fmt.allocPrint(caller.local_arena, "{s}{s}", .{ old_url[0..base_end], normalized_hash });
        return caller.scheduleNavigation(target_url, .{
            .reason = .script,
            .kind = .{ .replace = null },
        }, .{ .script = target });
    }

    pub fn getAncestorOrigins(self: *CrossOriginLocation) !*DOMStringList {
        return self.window._location.getAncestorOrigins();
    }

    pub fn toString(_: *const CrossOriginLocation) ![]const u8 {
        return error.SecurityError;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(CrossOriginLocation);

        pub const Meta = struct {
            pub const name = "CrossOriginLocation";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const toString = bridge.function(CrossOriginLocation.toString, .{});
        pub const href = bridge.accessor(CrossOriginLocation.deny, CrossOriginLocation.setHref, .{});
        pub const origin = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const protocol = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const host = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const hostname = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const port = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const pathname = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const search = bridge.accessor(CrossOriginLocation.deny, null, .{});
        pub const hash = bridge.accessor(CrossOriginLocation.deny, CrossOriginLocation.setHash, .{});
        pub const ancestorOrigins = bridge.accessor(CrossOriginLocation.getAncestorOrigins, null, .{});
        pub const assign = bridge.function(CrossOriginLocation.assign, .{});
        pub const replace = bridge.function(CrossOriginLocation.replace, .{});
    };
};

const testing = @import("../../testing.zig");
test "WebApi: Window" {
    testing.expectLog(&.{.http}); // stop aborts
    try testing.htmlRunner("window", .{});
}

test "WebApi: Window scroll" {
    try testing.htmlRunner("window_scroll.html", .{});
}

test "WebApi: Window.onerror" {
    try testing.htmlRunner("event/report_error.html", .{});
}

test "WebApi: Window cross-origin location" {
    try testing.htmlRunner("frames/cross_origin_location.html", .{ .timeout_ms = 8000 });
}

test "WebApi: Window cross-origin top navigation" {
    try testing.htmlRunner("frames/top_nav.html", .{ .timeout_ms = 8000 });
}

test "WebApi: Window sandbox top navigation" {
    try testing.htmlRunner("frames/sandbox_top.html", .{});
}

test "WebApi: Window cross-origin top script navigation" {
    try testing.htmlRunner("frames/wx_top.html", .{ .timeout_ms = 8000 });
}

test "Window: postMessage checks the destination at dispatch" {
    const frame = try testing.createFrame();
    defer testing.test_session.closeAllPages();

    var ls: js.Local.Scope = undefined;
    frame.js.localScope(&ls);
    defer ls.deinit();

    // Change just the destination origin between queueing and dispatch. A
    // real navigation may cancel the tasks and mask a send-time-only check.
    frame.origin = "http://localhost:8000";
    _ = try ls.local.exec(
        \\globalThis.seen = [];
        \\onmessage = e => seen.push(e.data + ':' + e.origin);
        \\postMessage('old', '/');
        \\postMessage('new', 'http://localhost:8001');
        \\postMessage('any', '*');
    , null);
    frame.origin = "http://localhost:8001";
    try frame.js.scheduler.run();
    try testing.expect((try ls.local.exec("seen.join(',') === 'new:http://localhost:8000,any:http://localhost:8000'", null)).toBool());

    _ = try ls.local.exec("onmessage = null; postMessage({ unobserved: true }, '/')", null);
    try frame.js.scheduler.run();
    _ = try ls.local.exec("postMessage({ cancelled: true }, '/')", null);
    frame.js.scheduler.reset();
}
