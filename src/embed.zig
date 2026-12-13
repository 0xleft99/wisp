// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// In-process C ABI for the Rust `lightpanda` crate. The engine is linked as
// a shared library; callers do not spawn or embed the CLI binary.

const std = @import("std");
const builtin = @import("builtin");
const lp = @import("lightpanda");

const App = lp.App;
const Config = lp.Config;
const Browser = lp.Browser;
const Session = lp.Session;
const Notification = lp.Notification;
const js = lp.js;
const Cookie = lp.Cookie;
const Element = lp.Element;
const Node = lp.Node;
const Selector = lp.Selector;
const embed_trace = @import("embed_trace.zig");

pub const panic = lp.crash_handler.panic;

pub const std_options: std.Options = .{
    .signal_stack_size = null,
};

pub const LP_OK: c_int = 0;
pub const LP_ERR_INVALID: c_int = 1;
pub const LP_ERR_FINGERPRINT: c_int = 2;
pub const LP_ERR_NAVIGATE: c_int = 3;
pub const LP_ERR_EVAL: c_int = 4;
pub const LP_ERR_TIMEOUT: c_int = 5;
pub const LP_ERR_NO_PAGE: c_int = 6;
pub const LP_ERR_INTERNAL: c_int = 7;
pub const LP_ERR_NOT_FOUND: c_int = 8;

pub const LpBuf = extern struct {
    ptr: [*]u8 = undefined,
    len: usize = 0,
};

const default_fingerprint =
    "{\"preset\":\"chrome-win\",\"language\":\"zh-CN\",\"languages\":[\"zh-CN\",\"zh\",\"en\"],\"timezone\":\"Asia/Shanghai\",\"locale\":\"zh-CN\"}";

const Runtime = struct {
    allocator: std.mem.Allocator,
    app: *App,
    browser: Browser,
    notification: *Notification,
    session: *Session,
    page: ?Session.PageHandle = null,
    frame_id: ?u32 = null,
    wait_ms: u32 = 15_000,
    last_error: [256:0]u8 = [_:0]u8{0} ** 256,
    inject_scripts: std.ArrayList([]const u8) = .empty,
    chrome_compat_added: bool = false,
    fingerprint_json: ?[]u8 = null,
    user_agent: ?[]u8 = null,
    proxy: ?[]u8 = null,
    dialog_accept: bool = false,
    dialog_prompt: ?[]u8 = null,
    dialog_armed: bool = false,
    dialog_bound: bool = false,
    observed: embed_trace.State = .{},
    observing: bool = false,
    downloads: std.ArrayList(DownloadRec) = .empty,
    download_bound: bool = false,
};

const DownloadRec = struct {
    guid: []u8,
    url: []u8,
    filename: []u8,
    path: []u8,
    state: []const u8,
    received: u64 = 0,
    total: u64 = 0,
};

var process_app: ?*App = null;
var process_config: Config = undefined;
var process_config_ready: bool = false;

fn envU32(names: []const [:0]const u8, default: u32, min: u32, max: u32) u32 {
    for (names) |name| {
        const raw = std.c.getenv(name) orelse continue;
        const n = std.fmt.parseInt(u32, std.mem.span(raw), 10) catch continue;
        return std.math.clamp(n, min, max);
    }
    return default;
}

fn envLoadResources() Config.LoadResources {
    const raw = std.c.getenv("LIGHTPANDA_LOAD_RESOURCES") orelse return .{};
    var out = Config.LoadResources{};
    var it = std.mem.splitScalar(u8, std.mem.span(raw), ',');
    while (it.next()) |part| {
        const p = std.mem.trim(u8, part, " \t");
        if (p.len == 0) continue;
        if (std.ascii.eqlIgnoreCase(p, "all")) {
            return .{ .image = true, .iframe = true, .worker = true, .stylesheet = true };
        }
        if (std.ascii.eqlIgnoreCase(p, "none") or std.ascii.eqlIgnoreCase(p, "off")) {
            return .{};
        }
        if (std.ascii.eqlIgnoreCase(p, "image") or std.ascii.eqlIgnoreCase(p, "images")) out.image = true;
        if (std.ascii.eqlIgnoreCase(p, "iframe") or std.ascii.eqlIgnoreCase(p, "iframes")) out.iframe = true;
        if (std.ascii.eqlIgnoreCase(p, "worker") or std.ascii.eqlIgnoreCase(p, "workers")) out.worker = true;
        if (std.ascii.eqlIgnoreCase(p, "stylesheet") or std.ascii.eqlIgnoreCase(p, "css")) out.stylesheet = true;
    }
    return out;
}

fn applyEmbedLimits(config: *Config) void {
    const heap = envU32(&.{ "LIGHTPANDA_V8_MAX_HEAP_MB", "WISP_V8_MAX_HEAP_MB" }, 256, 64, 2048);
    const cache = envU32(&.{"LIGHTPANDA_HTTP_CACHE_ENTRIES"}, 64, 8, 1000);
    const conc = envU32(&.{"LIGHTPANDA_HTTP_MAX_CONCURRENT"}, 8, 2, 40);
    switch (config.mode) {
        .fetch => |*opts| {
            if (opts.v8_max_heap_mb == null) opts.v8_max_heap_mb = heap;
            opts.http_cache_entry_limit = cache;
            opts.http_max_concurrent = @as(u8, @intCast(conc));
            // Default 5s drops captcha scripts on a slow tunnel. 15s still fails
            // a dead exit, but a slow one can finish tcaptcha-frame.
            if (opts.http_timeout == null) {
                const ms = envU32(&.{"LIGHTPANDA_HTTP_TIMEOUT_MS"}, 15_000, 1_000, 60_000);
                opts.http_timeout = @intCast(ms);
            }
        },
        else => {},
    }
}

fn trimNativeHeap() void {
    if (comptime builtin.os.tag == .linux) {
        const malloc_trim = struct {
            extern "c" fn malloc_trim(pad: usize) c_int;
        }.malloc_trim;
        _ = malloc_trim(0);
    }
}

/// Bytes pinned since the last flush. Above this, one moderate V8 GC is
/// worth it; smaller deltas stay on the fast path.
const external_pressure_bytes: i64 = 32 * 1024 * 1024;

/// Destroy queued pages and hand freed arenas back to the OS.
/// Skips a V8 GC unless this flush just attributed a large pinned delta.
fn reclaimNative(rt: *Runtime) void {
    const pending = rt.browser.arena_account.pending;
    rt.session.processDestroyQueues();
    rt.browser.flushArenaMemory();
    rt.browser.arena_pool.purgeIdle();
    trimNativeHeap();
    if (pending < external_pressure_bytes) return;
    rt.browser.env.memoryPressureNotification(.moderate);
    rt.browser.env.runMicrotasks();
    rt.browser.env.runIdleTasks();
    rt.session.processDestroyQueues();
    rt.browser.flushArenaMemory();
    rt.browser.arena_pool.purgeIdle();
    trimNativeHeap();
}

fn selfRssBytes() u64 {
    if (comptime builtin.os.tag != .linux) return 0;
    const c = struct {
        extern "c" fn fopen(path: [*:0]const u8, mode: [*:0]const u8) ?*anyopaque;
        extern "c" fn fread(ptr: [*]u8, size: usize, n: usize, stream: *anyopaque) usize;
        extern "c" fn fclose(stream: *anyopaque) c_int;
    };
    const file = c.fopen("/proc/self/status", "r") orelse return 0;
    defer _ = c.fclose(file);
    var buf: [4096]u8 = undefined;
    const n = c.fread(&buf, 1, buf.len, file);
    if (n == 0) return 0;
    var it = std.mem.splitScalar(u8, buf[0..n], '\n');
    while (it.next()) |line| {
        const rest = std.mem.trimStart(u8, line, " \t");
        const tail = std.mem.cutPrefix(u8, rest, "VmRSS:") orelse continue;
        const kb = std.fmt.parseInt(u64, std.mem.trim(u8, tail, " \tkB"), 10) catch return 0;
        return kb * 1024;
    }
    return 0;
}

fn reclaimHeap(rt: *Runtime, level: js.Isolate.MemoryPressureLevel) void {
    // Embed `goto("about:blank")` only queues the old Page. If we never drain
    // that queue, every drop_page keeps its XHR arenas. Flush pinned bytes so
    // V8 will actually collect the wrappers and run finalizers.
    rt.session.processDestroyQueues();
    rt.browser.flushArenaMemory();
    rt.browser.env.memoryPressureNotification(level);
    rt.browser.env.runMicrotasks();
    rt.browser.env.runIdleTasks();
    rt.session.processDestroyQueues();
    rt.browser.flushArenaMemory();
    rt.browser.arena_pool.purgeIdle();
    trimNativeHeap();
}

fn processApp(allocator: std.mem.Allocator) !*App {
    if (process_app) |app| return app;
    process_config = try Config.init(allocator, "lightpanda", .{ .fetch = .{ .watchdog_ms = 0 } });
    applyEmbedLimits(&process_config);
    process_config_ready = true;
    errdefer {
        process_config.deinit(allocator);
        process_config_ready = false;
    }
    const app = try App.init(allocator, &process_config);
    process_app = app;
    return app;
}

fn setError(rt: *Runtime, msg: []const u8) void {
    // `fail` often passes `last_error` back in. `@memcpy` aborts when the
    // slices alias, which hid the real eval error.
    const n = @min(msg.len, rt.last_error.len);
    if (n > 0) std.mem.copyForwards(u8, rt.last_error[0..n], msg[0..n]);
    rt.last_error[n] = 0;
}

fn fail(rt: *Runtime, code: c_int, msg: []const u8) c_int {
    setError(rt, msg);
    return code;
}

fn slice(ptr: [*]const u8, len: usize) []const u8 {
    return ptr[0..len];
}

fn bindInject(rt: *Runtime) void {
    rt.session.inject_scripts = rt.inject_scripts.items;
}

fn addInjectOwned(rt: *Runtime, src: []const u8) !void {
    const copy = try rt.allocator.dupe(u8, src);
    errdefer rt.allocator.free(copy);
    try rt.inject_scripts.append(rt.allocator, copy);
    bindInject(rt);
}

fn ensureChromeCompat(rt: *Runtime) void {
    if (rt.chrome_compat_added) return;
    if (!lp.fingerprint.isChromeLike()) return;
    rt.chrome_compat_added = true;
}

fn ownSlice(allocator: std.mem.Allocator, bytes: []const u8) !LpBuf {
    if (bytes.len == 0) {
        return .{ .ptr = undefined, .len = 0 };
    }
    const copy = try allocator.dupe(u8, bytes);
    return .{ .ptr = copy.ptr, .len = copy.len };
}

fn storeFingerprint(rt: *Runtime, json: []const u8) !void {
    const copy = try rt.allocator.dupe(u8, json);
    if (rt.fingerprint_json) |old| rt.allocator.free(old);
    rt.fingerprint_json = copy;
}

fn storeUserAgent(rt: *Runtime, ua: []const u8) !void {
    const copy = try rt.allocator.dupe(u8, ua);
    if (rt.user_agent) |old| rt.allocator.free(old);
    rt.user_agent = copy;
}

fn activate(rt: *Runtime) void {
    if (rt.fingerprint_json) |json| {
        lp.fingerprint.loadJson(json) catch {};
    } else {
        lp.fingerprint.clear();
    }
    if (rt.user_agent) |ua| {
        var aw: std.Io.Writer.Allocating = .init(rt.allocator);
        defer aw.deinit();
        aw.writer.writeAll("{\"userAgent\":") catch return;
        std.json.Stringify.value(ua, .{}, &aw.writer) catch return;
        aw.writer.writeByte('}') catch return;
        lp.fingerprint.mergeJson(aw.written()) catch {};
    }
    lp.fingerprint.apply(&rt.browser) catch {};
    ensureChromeCompat(rt);
}

fn require(rt: ?*Runtime) ?*Runtime {
    const runtime = rt orelse return null;
    activate(runtime);
    return runtime;
}

fn currentPage(rt: *Runtime) ?Session.PageHandle {
    if (rt.page) |handle| {
        if (handle.page() != null) return handle;
        rt.page = null;
        rt.frame_id = null;
    }
    if (rt.session.primaryPage()) |handle| {
        rt.page = handle;
        return handle;
    }
    return null;
}

fn currentFrame(rt: *Runtime) ?*lp.Frame {
    if (rt.frame_id) |fid| {
        if (rt.session.findFrameByFrameId(fid)) |frame| return frame;
        rt.frame_id = null;
    }
    const handle = currentPage(rt) orelse return null;
    return handle.frame();
}

fn waitUntilFromInt(v: c_int) lp.Config.WaitUntil {
    return switch (v) {
        1 => .domcontentloaded,
        2 => .networkalmostidle,
        3 => .networkidle,
        4 => .done,
        else => .load,
    };
}

fn resolveNode(frame: *lp.Frame, selector: []const u8) !*Node {
    const light = Selector.querySelector(frame.document.asNode(), selector, frame) catch |err| {
        return switch (err) {
            error.OutOfMemory => error.OutOfMemory,
            else => error.InvalidSelector,
        };
    };
    if (light) |el| return el.asNode();
    if (try queryPierce(frame.document.asNode(), selector, frame)) |el| return el.asNode();
    return error.SelectorNotFound;
}

/// Walk light DOM and hosted shadow roots (open and closed).
fn queryPierce(node: *Node, selector: []const u8, frame: *lp.Frame) !?*Element {
    if (node.is(Element)) |el| {
        if (Selector.matches(el, selector, frame) catch false) return el;
        if (el.hostedShadowRoot(frame)) |sr| {
            if (try queryPierce(sr.asNode(), selector, frame)) |hit| return hit;
        }
    }
    var child = node.firstChild();
    while (child) |c| {
        if (try queryPierce(c, selector, frame)) |hit| return hit;
        child = c.nextSibling();
    }
    return null;
}

fn afterAction(rt: *Runtime, frame: *lp.Frame) void {
    const root_id = frame._page.frame._frame_id;
    const navigated = rt.session.processQueuedNavigation() catch false;
    if (!navigated) return;
    var runner = rt.session.runner(.{});
    runner.waitForFrame(root_id, rt.wait_ms, .{ .until = .load }) catch {};
    if (rt.page) |handle| {
        if (handle.page() == null) {
            rt.page = rt.session.primaryPage();
            rt.frame_id = null;
        }
    }
}

fn parseSameSite(value: ?[]const u8) Cookie.SameSite {
    const same_site = value orelse return .none;
    if (std.ascii.eqlIgnoreCase(same_site, "strict")) return .strict;
    if (std.ascii.eqlIgnoreCase(same_site, "lax")) return .lax;
    return .none;
}

const JsonCookie = struct {
    name: []const u8,
    value: []const u8,
    domain: ?[]const u8 = null,
    path: ?[]const u8 = "/",
    expires: ?f64 = null,
    secure: ?bool = null,
    httpOnly: ?bool = null,
    sameSite: ?[]const u8 = null,
    url: ?[]const u8 = null,
};

fn addJsonCookie(rt: *Runtime, jc: JsonCookie) !void {
    var arena = std.heap.ArenaAllocator.init(rt.session.cookie_jar.allocator);
    errdefer arena.deinit();
    const a = arena.allocator();
    // Explicit `domain` does not need the current page. Only derive host
    // from the page when the cookie omitted both `url` and `domain`.
    const url: ?[:0]const u8 = if (jc.url) |u|
        try a.dupeZ(u8, u)
    else if (jc.domain == null) blk: {
        if (currentFrame(rt)) |frame| break :blk frame.url;
        break :blk null;
    } else null;
    const cookie = Cookie{
        .arena = arena,
        .name = try a.dupe(u8, jc.name),
        .value = try a.dupe(u8, jc.value),
        .domain = try Cookie.parseDomain(a, url, jc.domain),
        .path = if (jc.path == null) "/" else try Cookie.parsePath(a, url, jc.path),
        .expires = jc.expires,
        .secure = jc.secure orelse if (url) |u| std.mem.startsWith(u8, u, "https://") else false,
        .http_only = jc.httpOnly orelse false,
        .same_site = parseSameSite(jc.sameSite),
    };
    try rt.session.cookie_jar.add(cookie, lp.datetime.timestamp(.real), true);
}

fn writeCookiesJson(rt: *Runtime, w: *std.Io.Writer) !void {
    rt.session.cookie_jar.removeExpired(null);
    try w.writeByte('[');
    for (rt.session.cookie_jar.cookies.items, 0..) |c, i| {
        if (i > 0) try w.writeByte(',');
        try std.json.Stringify.value(.{
            .name = c.name,
            .value = c.value,
            .domain = c.domain,
            .path = c.path,
            .expires = c.expires,
            .secure = c.secure,
            .httpOnly = c.http_only,
            .sameSite = @tagName(c.same_site),
        }, .{}, w);
    }
    try w.writeByte(']');
}

fn writeStorageJson(rt: *Runtime, local: bool, w: *std.Io.Writer) !void {
    try w.writeByte('{');
    var it = rt.session.storage_shed._origins.iterator();
    var first = true;
    while (it.next()) |kv| {
        const lookup = if (local) &kv.value_ptr.*.local else &kv.value_ptr.*.session;
        if (lookup.getLength() == 0) continue;
        if (!first) try w.writeByte(',');
        first = false;
        try std.json.Stringify.value(kv.key_ptr.*, .{}, w);
        try w.writeByte(':');
        try w.writeByte('{');
        var dit = lookup._data.iterator();
        var dfirst = true;
        while (dit.next()) |entry| {
            if (!dfirst) try w.writeByte(',');
            dfirst = false;
            try std.json.Stringify.value(entry.key_ptr.*, .{}, w);
            try w.writeByte(':');
            try std.json.Stringify.value(entry.value_ptr.*, .{}, w);
        }
        try w.writeByte('}');
    }
    try w.writeByte('}');
}

fn setStorageJson(rt: *Runtime, local: bool, json: []const u8) !void {
    const parsed = try std.json.parseFromSlice(std.json.Value, rt.allocator, json, .{});
    defer parsed.deinit();
    if (parsed.value != .object) return error.InvalidStorageJson;
    var oit = parsed.value.object.iterator();
    while (oit.next()) |origin_ent| {
        if (origin_ent.value_ptr.* != .object) return error.InvalidStorageJson;
        const bucket = try rt.session.storage_shed.getOrPut(rt.allocator, origin_ent.key_ptr.*);
        const lookup = if (local) &bucket.local else &bucket.session;
        lookup.clear();
        var kit = origin_ent.value_ptr.object.iterator();
        while (kit.next()) |item| {
            switch (item.value_ptr.*) {
                .string => |s| try lookup.setItem(item.key_ptr.*, s),
                else => {
                    var aw: std.Io.Writer.Allocating = .init(rt.allocator);
                    defer aw.deinit();
                    try std.json.Stringify.value(item.value_ptr.*, .{}, &aw.writer);
                    try lookup.setItem(item.key_ptr.*, aw.written());
                },
            }
        }
    }
}

fn clearStorageKind(rt: *Runtime, local: ?bool) void {
    var it = rt.session.storage_shed._origins.iterator();
    while (it.next()) |kv| {
        if (local) |only| {
            if (only) kv.value_ptr.*.local.clear() else kv.value_ptr.*.session.clear();
        } else {
            kv.value_ptr.*.local.clear();
            kv.value_ptr.*.session.clear();
        }
    }
}

fn writeSessionJson(rt: *Runtime, w: *std.Io.Writer) !void {
    try w.writeAll("{\"cookies\":");
    try writeCookiesJson(rt, w);
    try w.writeAll(",\"localStorage\":");
    try writeStorageJson(rt, true, w);
    try w.writeAll(",\"sessionStorage\":");
    try writeStorageJson(rt, false, w);
    if (rt.user_agent) |ua| {
        try w.writeAll(",\"userAgent\":");
        try std.json.Stringify.value(ua, .{}, w);
    }
    if (rt.fingerprint_json) |fp| {
        try w.writeAll(",\"fingerprint\":");
        if (fp.len > 0 and fp[0] == '{') {
            try w.writeAll(fp);
        } else {
            try std.json.Stringify.value(fp, .{}, w);
        }
    }
    if (rt.proxy) |p| {
        try w.writeAll(",\"proxy\":");
        try std.json.Stringify.value(p, .{}, w);
    }
    try w.writeAll(",\"extraHeaders\":{");
    for (rt.browser.http_client.extra_headers.items, 0..) |h, i| {
        if (i > 0) try w.writeByte(',');
        try std.json.Stringify.value(h.name, .{}, w);
        try w.writeByte(':');
        try std.json.Stringify.value(h.value, .{}, w);
    }
    try w.writeAll("}}");
}

fn setSessionJson(rt: *Runtime, json: []const u8) !void {
    const parsed = try std.json.parseFromSlice(std.json.Value, rt.allocator, json, .{});
    defer parsed.deinit();
    if (parsed.value != .object) return error.InvalidSessionJson;
    const obj = parsed.value.object;

    if (obj.get("cookies")) |cookies| {
        if (cookies != .array) return error.InvalidSessionJson;
        var aw: std.Io.Writer.Allocating = .init(rt.allocator);
        defer aw.deinit();
        try std.json.Stringify.value(cookies, .{}, &aw.writer);
        rt.session.cookie_jar.clearRetainingCapacity();
        const parsed_cookies = try std.json.parseFromSlice([]const JsonCookie, rt.allocator, aw.written(), .{
            .ignore_unknown_fields = true,
        });
        defer parsed_cookies.deinit();
        for (parsed_cookies.value) |jc| try addJsonCookie(rt, jc);
    }
    if (obj.get("localStorage")) |ls| {
        if (ls != .object) return error.InvalidSessionJson;
        var aw: std.Io.Writer.Allocating = .init(rt.allocator);
        defer aw.deinit();
        try std.json.Stringify.value(ls, .{}, &aw.writer);
        clearStorageKind(rt, true);
        try setStorageJson(rt, true, aw.written());
    }
    if (obj.get("sessionStorage")) |ss| {
        if (ss != .object) return error.InvalidSessionJson;
        var aw: std.Io.Writer.Allocating = .init(rt.allocator);
        defer aw.deinit();
        try std.json.Stringify.value(ss, .{}, &aw.writer);
        clearStorageKind(rt, false);
        try setStorageJson(rt, false, aw.written());
    }
    if (obj.get("userAgent")) |ua| {
        if (ua != .string) return error.InvalidSessionJson;
        try storeUserAgent(rt, ua.string);
    }
    if (obj.get("fingerprint")) |fp| {
        switch (fp) {
            .object => {
                var aw: std.Io.Writer.Allocating = .init(rt.allocator);
                defer aw.deinit();
                try std.json.Stringify.value(fp, .{}, &aw.writer);
                try storeFingerprint(rt, aw.written());
            },
            .string => try storeFingerprint(rt, fp.string),
            else => return error.InvalidSessionJson,
        }
    }
    if (obj.get("proxy")) |proxy| {
        switch (proxy) {
            .null => {
                rt.browser.http_client.changeProxy(null) catch {};
                if (rt.proxy) |old| {
                    rt.allocator.free(old);
                    rt.proxy = null;
                }
            },
            .string => {
                const z = try rt.allocator.dupeZ(u8, proxy.string);
                defer rt.allocator.free(z);
                try rt.browser.http_client.changeProxy(z);
                const owned = try rt.allocator.dupe(u8, proxy.string);
                if (rt.proxy) |old| rt.allocator.free(old);
                rt.proxy = owned;
            },
            else => return error.InvalidSessionJson,
        }
    }
    if (obj.get("extraHeaders")) |headers| {
        if (headers != .object) return error.InvalidSessionJson;
        rt.browser.http_client.clearExtraHeaders();
        var it = headers.object.iterator();
        while (it.next()) |ent| {
            if (ent.value_ptr.* != .string) return error.InvalidSessionJson;
            try rt.browser.http_client.setExtraHeader(ent.key_ptr.*, ent.value_ptr.string);
        }
    }
    activate(rt);
}

fn onDialogOpening(ctx: *anyopaque, msg: *const Notification.JavascriptDialogOpening) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    if (!rt.dialog_armed) return;
    msg.response.accept = rt.dialog_accept;
    msg.response.prompt_text = rt.dialog_prompt;
    rt.dialog_armed = false;
}

fn writeFrameJson(w: *std.Io.Writer, frame: *lp.Frame, parent: ?u32, first: *bool) !void {
    if (!first.*) try w.writeByte(',');
    first.* = false;
    try w.writeByte('{');
    try w.writeAll("\"id\":");
    try w.print("{d}", .{frame._frame_id});
    try w.writeAll(",\"url\":");
    try std.json.Stringify.value(frame.url, .{}, w);
    try w.writeAll(",\"parent\":");
    if (parent) |p| {
        try w.print("{d}", .{p});
    } else {
        try w.writeAll("null");
    }
    try w.writeByte('}');
    for (frame.child_frames.items) |child| {
        try writeFrameJson(w, child, frame._frame_id, first);
    }
}

fn livePages(rt: *Runtime) []*lp.Page {
    return rt.session.pages.items;
}

fn pageAt(rt: *Runtime, index: u32) ?*lp.Page {
    var i: u32 = 0;
    for (rt.session.pages.items) |page| {
        if (page.replaces != null) continue;
        if (i == index) return page;
        i += 1;
    }
    return null;
}

fn countLivePages(rt: *Runtime) u32 {
    var n: u32 = 0;
    for (rt.session.pages.items) |page| {
        if (page.replaces == null) n += 1;
    }
    return n;
}

fn evalResultText(allocator: std.mem.Allocator, value: js.Value, as_json: bool) ![]u8 {
    if (value.isUndefined() or value.isFunction() or value.isSymbol()) {
        return allocator.dupe(u8, if (as_json) "null" else "");
    }
    if (as_json or ((value.isObject() or value.isArray()) and !value.isNativeError())) {
        const json = try value.toJson(allocator);
        if (std.mem.eql(u8, json, "undefined")) {
            allocator.free(json);
            return allocator.dupe(u8, "null");
        }
        return json;
    }
    return value.toStringSliceWithAlloc(allocator);
}

fn evalInFrame(rt: *Runtime, frame: *lp.Frame, src: []const u8, as_json: bool) ![]u8 {
    var ls: js.Local.Scope = undefined;
    frame.js.localScope(&ls);
    defer ls.deinit();

    var try_catch: js.TryCatch = undefined;
    try_catch.init(&ls.local);
    defer try_catch.deinit();

    const block = std.fmt.allocPrintSentinel(rt.allocator, "{{ {s}\n}}", .{src}, 0) catch return error.OutOfMemory;
    defer rt.allocator.free(block);
    const iife = std.fmt.allocPrintSentinel(rt.allocator, "(async function(){{ \"use strict\"; {s} }})()", .{src}, 0) catch return error.OutOfMemory;
    defer rt.allocator.free(iife);

    var value = ls.local.compileAndRun(block, "lightpanda-eval") catch |err| blk: {
        if (err == error.CompilationError) {
            break :blk ls.local.compileAndRun(iife, "lightpanda-eval") catch |err2| {
                const caught = try_catch.caughtOrError(rt.allocator, err2);
                if (caught.exception) |ex| setError(rt, ex) else setError(rt, @errorName(err2));
                if (rt.observed.on) {
                    embed_trace.noteScript(&rt.observed, rt.allocator, 0, "eval:lightpanda-eval", false, src);
                    embed_trace.addFailure(&rt.observed, rt.allocator, "eval", std.mem.sliceTo(&rt.last_error, 0), "eval:lightpanda-eval");
                }
                return error.EvalFailed;
            };
        }
        const caught = try_catch.caughtOrError(rt.allocator, err);
        if (caught.exception) |ex| setError(rt, ex) else setError(rt, @errorName(err));
        if (rt.observed.on) {
            embed_trace.noteScript(&rt.observed, rt.allocator, 0, "eval:lightpanda-eval", false, src);
            embed_trace.addFailure(&rt.observed, rt.allocator, "eval", std.mem.sliceTo(&rt.last_error, 0), "eval:lightpanda-eval");
        }
        return error.EvalFailed;
    };

    if (value.isPromise()) {
        const promise = value.toPromise();
        promise.markAsHandled();
        var runner = rt.session.runner(.{});
        const timer: std.Io.Timestamp = .now(lp.io, .boot);
        while (promise.state() == .pending) {
            const elapsed: u32 = @intCast(timer.untilNow(lp.io, .boot).toMilliseconds());
            if (elapsed >= rt.wait_ms) return error.Timeout;
            const budget = @min(rt.wait_ms - elapsed, 50);
            _ = runner.tickForFrame(frame._frame_id, budget, .{ .until = .done }) catch return error.EvalFailed;
        }
        if (promise.state() == .rejected) {
            setError(rt, "promise rejected");
            return error.EvalFailed;
        }
        value = promise.result();
        if (value.isUndefined()) {
            if (rt.observed.on) embed_trace.noteScript(&rt.observed, rt.allocator, 0, "eval:lightpanda-eval", true, src);
            return rt.allocator.dupe(u8, if (as_json) "null" else "");
        }
    }

    if (rt.observed.on) embed_trace.noteScript(&rt.observed, rt.allocator, 0, "eval:lightpanda-eval", true, src);
    const pending = rt.browser.arena_account.pending;
    rt.session.processDestroyQueues();
    rt.browser.flushArenaMemory();
    if (pending >= external_pressure_bytes) reclaimHeap(rt, .moderate);
    return evalResultText(rt.allocator, value, as_json);
}

fn freeObserved(rt: *Runtime) void {
    embed_trace.clear(&rt.observed, rt.allocator);
}

fn onRequestStart(ctx: *anyopaque, msg: *const Notification.RequestStart) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.onRequestStart(&rt.observed, rt.allocator, msg);
}

fn onResponseHeader(ctx: *anyopaque, msg: *const Notification.ResponseHeaderDone) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.onResponseHeader(&rt.observed, rt.allocator, msg);
}

fn onResponseData(ctx: *anyopaque, msg: *const Notification.ResponseData) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.onResponseData(&rt.observed, rt.allocator, msg);
}

fn onRequestDone(ctx: *anyopaque, msg: *const Notification.RequestDone) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.onRequestDone(&rt.observed, rt.allocator, msg);
}

fn onRequestFail(ctx: *anyopaque, msg: *const Notification.RequestFail) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.onRequestFail(&rt.observed, rt.allocator, msg);
}

fn onConsoleMessage(ctx: *anyopaque, msg: *const Notification.ConsoleMessage) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    if (!rt.observed.on) return;
    var aw: std.Io.Writer.Allocating = .init(rt.allocator);
    defer aw.deinit();
    aw.writer.print("[{s}]", .{@tagName(msg.type)}) catch return;
    for (msg.values) |value| {
        aw.writer.writeByte(' ') catch break;
        const s = value.toStringSliceWithAlloc(rt.allocator) catch continue;
        defer rt.allocator.free(s);
        aw.writer.writeAll(s) catch {};
    }
    const text = aw.written();
    const kind: []const u8 = switch (msg.type) {
        .@"error", .fatal => "console",
        else => "console",
    };
    if (msg.type == .@"error" or msg.type == .fatal) {
        embed_trace.addFailure(&rt.observed, rt.allocator, kind, text, msg.url);
    }
}

fn sinkEnv(
    ctx: *anyopaque,
    api: []const u8,
    kind: lp.sdk_trace.Kind,
    args: ?[]const u8,
    value: []const u8,
    realm: lp.sdk_trace.Realm,
) void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    if (!rt.observed.on) return;
    embed_trace.noteEnv(&rt.observed, rt.allocator, api, kind, args, value, realm);
}

fn sinkScript(ctx: *anyopaque, kind_tag: u8, url: []const u8, ok: bool, preview: []const u8) void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    if (!rt.observed.on) return;
    embed_trace.noteScript(&rt.observed, rt.allocator, kind_tag, url, ok, preview);
}

fn sinkMedia(ctx: *anyopaque, info: lp.sdk_trace.MediaTap) void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    if (!rt.observed.on) return;
    embed_trace.noteMedia(&rt.observed, rt.allocator, info);
}

fn sinkStream(ctx: *anyopaque, info: lp.sdk_trace.StreamTap) void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    embed_trace.noteStream(&rt.observed, rt.allocator, info);
}

fn observeOn(rt: *Runtime) !void {
    if (rt.observing) return;
    try rt.notification.register(.http_request_start, rt, onRequestStart);
    try rt.notification.register(.http_response_header_done, rt, onResponseHeader);
    try rt.notification.register(.http_response_data, rt, onResponseData);
    try rt.notification.register(.http_request_done, rt, onRequestDone);
    try rt.notification.register(.http_request_fail, rt, onRequestFail);
    try rt.notification.register(.console_message, rt, onConsoleMessage);
    rt.browser.http_client.notify_network = true;
    rt.observing = true;
    if (lp.sdk_trace.ctx == null) lp.sdk_trace.ctx = rt;
    lp.sdk_trace.stream_fn = sinkStream;
}

fn observeOff(rt: *Runtime) void {
    if (!rt.observing) return;
    rt.notification.unregister(.http_request_start, rt);
    rt.notification.unregister(.http_response_header_done, rt);
    rt.notification.unregister(.http_response_data, rt);
    rt.notification.unregister(.http_request_done, rt);
    rt.notification.unregister(.http_request_fail, rt);
    rt.notification.unregister(.console_message, rt);
    rt.browser.http_client.notify_network = false;
    rt.observing = false;
    if (lp.sdk_trace.env_fn == null and lp.sdk_trace.ctx == @as(*anyopaque, rt)) {
        lp.sdk_trace.ctx = null;
        lp.sdk_trace.stream_fn = null;
    }
}

fn bindTraceSink(rt: *Runtime) void {
    lp.sdk_trace.ctx = rt;
    lp.sdk_trace.env_fn = sinkEnv;
    lp.sdk_trace.script_fn = sinkScript;
    lp.sdk_trace.media_fn = sinkMedia;
    lp.sdk_trace.stream_fn = sinkStream;
}

fn unbindTraceSink(rt: *Runtime) void {
    if (lp.sdk_trace.ctx == @as(*anyopaque, rt)) {
        lp.sdk_trace.clear();
    }
}

extern "c" fn setenv(name: [*:0]const u8, value: [*:0]const u8, overwrite: c_int) c_int;
extern "c" fn tzset() void;

fn applyHostLocale() void {
    _ = setenv("TZ", "Asia/Shanghai", 0);
    _ = setenv("LANG", "zh_CN.UTF-8", 0);
    _ = setenv("LC_ALL", "zh_CN.UTF-8", 0);
    tzset();
}

export fn lp_runtime_new() ?*Runtime {
    applyHostLocale();
    const allocator = std.heap.c_allocator;
    const rt = allocator.create(Runtime) catch return null;
    rt.* = .{
        .allocator = allocator,
        .app = undefined,
        .browser = undefined,
        .notification = undefined,
        .session = undefined,
    };

    rt.app = processApp(allocator) catch {
        allocator.destroy(rt);
        return null;
    };

    rt.browser.init(rt.app, .{}) catch {
        allocator.destroy(rt);
        return null;
    };

    rt.notification = Notification.init(allocator) catch {
        rt.browser.deinit();
        allocator.destroy(rt);
        return null;
    };

    rt.session = rt.browser.newSession(rt.notification) catch {
        rt.notification.deinit();
        rt.browser.deinit();
        allocator.destroy(rt);
        return null;
    };

    rt.session.load_resources = envLoadResources();

    storeFingerprint(rt, default_fingerprint) catch {};
    activate(rt);

    return rt;
}

export fn lp_runtime_free(rt: ?*Runtime) void {
    const runtime = rt orelse return;
    const allocator = runtime.allocator;
    observeOff(runtime);
    unbindTraceSink(runtime);
    embed_trace.deinit(&runtime.observed, allocator);
    runtime.session.inject_scripts = &.{};
    for (runtime.inject_scripts.items) |s| allocator.free(s);
    runtime.inject_scripts.deinit(allocator);
    if (runtime.fingerprint_json) |s| allocator.free(s);
    if (runtime.user_agent) |s| allocator.free(s);
    if (runtime.proxy) |s| allocator.free(s);
    if (runtime.dialog_prompt) |s| allocator.free(s);
    if (runtime.dialog_bound) {
        runtime.notification.unregister(.javascript_dialog_opening, runtime);
    }
    if (runtime.download_bound) {
        runtime.notification.unregister(.download_will_begin, runtime);
        runtime.notification.unregister(.download_progress, runtime);
    }
    freeDownloads(runtime);
    runtime.downloads.deinit(runtime.allocator);
    lp.fingerprint.unapply(&runtime.browser);
    runtime.browser.deinit();
    runtime.notification.deinit();
    allocator.destroy(runtime);
}

export fn lp_last_error(rt: ?*const Runtime) [*:0]const u8 {
    const runtime = rt orelse return "null runtime";
    return &runtime.last_error;
}

export fn lp_set_wait_ms(rt: ?*Runtime, wait_ms: u32) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    runtime.wait_ms = if (wait_ms == 0) 15_000 else wait_ms;
    return LP_OK;
}

export fn lp_set_user_agent(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const ua = slice(ptr, len);
    if (ua.len == 0) return fail(runtime, LP_ERR_INVALID, "empty user-agent");
    storeUserAgent(runtime, ua) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    activate(runtime);
    return LP_OK;
}

export fn lp_set_fingerprint(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    const json = slice(ptr, len);
    if (json.len == 0) return fail(runtime, LP_ERR_INVALID, "empty fingerprint json");
    storeFingerprint(runtime, json) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    lp.fingerprint.loadJson(json) catch |err| {
        return fail(runtime, LP_ERR_FINGERPRINT, @errorName(err));
    };
    lp.fingerprint.apply(&runtime.browser) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    ensureChromeCompat(runtime);
    return LP_OK;
}

export fn lp_add_inject_script(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    const src = slice(ptr, len);
    if (src.len == 0) return fail(runtime, LP_ERR_INVALID, "empty inject script");
    addInjectOwned(runtime, src) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    return LP_OK;
}

export fn lp_clear_fingerprint(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    if (runtime.fingerprint_json) |s| {
        runtime.allocator.free(s);
        runtime.fingerprint_json = null;
    }
    if (runtime.user_agent) |s| {
        runtime.allocator.free(s);
        runtime.user_agent = null;
    }
    runtime.chrome_compat_added = false;
    lp.fingerprint.unapply(&runtime.browser);
    lp.fingerprint.clear();
    return LP_OK;
}

export fn lp_new_session(rt: ?*Runtime) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.session.closeAllPages();
    runtime.page = null;
    runtime.frame_id = null;
    runtime.session.cookie_jar.clearRetainingCapacity();
    runtime.session.storage_shed.deinit(runtime.allocator);
    runtime.session.storage_shed = .{};
    freeObserved(runtime);
    bindInject(runtime);
    // 换会话后把当前指纹重新套到 HTTP 客户端 / viewport，避免沿用上一页的 UA。
    activate(runtime);
    return LP_OK;
}

export fn lp_set_proxy(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    if (len == 0) {
        runtime.browser.http_client.changeProxy(null) catch |err| {
            return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
        };
        if (runtime.proxy) |old| {
            runtime.allocator.free(old);
            runtime.proxy = null;
        }
        return LP_OK;
    }
    const proxy = runtime.allocator.dupeZ(u8, slice(ptr, len)) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    defer runtime.allocator.free(proxy);
    runtime.browser.http_client.changeProxy(proxy) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    const owned = runtime.allocator.dupe(u8, slice(ptr, len)) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    if (runtime.proxy) |old| runtime.allocator.free(old);
    runtime.proxy = owned;
    return LP_OK;
}

export fn lp_set_extra_header(rt: ?*Runtime, nptr: [*]const u8, nlen: usize, vptr: [*]const u8, vlen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const name = slice(nptr, nlen);
    const value = slice(vptr, vlen);
    if (name.len == 0) return fail(runtime, LP_ERR_INVALID, "empty header name");
    runtime.browser.http_client.setExtraHeader(name, value) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    return LP_OK;
}

export fn lp_clear_extra_headers(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    runtime.browser.http_client.clearExtraHeaders();
    return LP_OK;
}

export fn lp_cookies(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    writeCookiesJson(runtime, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_set_cookies(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const parsed = std.json.parseFromSlice([]const JsonCookie, runtime.allocator, slice(ptr, len), .{
        .ignore_unknown_fields = true,
    }) catch |err| {
        return fail(runtime, LP_ERR_INVALID, @errorName(err));
    };
    defer parsed.deinit();
    for (parsed.value) |jc| {
        addJsonCookie(runtime, jc) catch |err| {
            return fail(runtime, LP_ERR_INVALID, @errorName(err));
        };
    }
    return LP_OK;
}

export fn lp_clear_cookies(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    runtime.session.cookie_jar.clearRetainingCapacity();
    return LP_OK;
}

export fn lp_storage(rt: ?*Runtime, kind: c_int, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    writeStorageJson(runtime, kind == 0, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_set_storage(rt: ?*Runtime, kind: c_int, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    setStorageJson(runtime, kind == 0, slice(ptr, len)) catch |err| {
        return fail(runtime, LP_ERR_INVALID, @errorName(err));
    };
    return LP_OK;
}

export fn lp_clear_storage(rt: ?*Runtime, kind: c_int) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    clearStorageKind(runtime, if (kind < 0) null else kind == 0);
    return LP_OK;
}

export fn lp_session(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    writeSessionJson(runtime, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_set_session(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    setSessionJson(runtime, slice(ptr, len)) catch |err| {
        return fail(runtime, LP_ERR_INVALID, @errorName(err));
    };
    return LP_OK;
}

fn navigateHandle(rt: *Runtime, handle: Session.PageHandle, url_z: [:0]const u8, timeout_ms: u32, until: lp.Config.WaitUntil) c_int {
    bindInject(rt);
    const frame = handle.frame() orelse return fail(rt, LP_ERR_NO_PAGE, "no page");
    // Fresh pages navigate in place. A live document must go through the
    // pending-page replacement path — Frame.navigate asserts waiting.
    const result = if (frame._load_state == .waiting)
        frame.navigate(url_z, .{})
    else
        rt.session.initiateRootNavigation(handle.frame_id, url_z, .{});
    result catch |err| {
        return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
    };
    return waitNavigation(rt, handle.frame_id, timeout_ms, until);
}

fn waitNavigation(rt: *Runtime, frame_id: u32, timeout_ms: u32, until: lp.Config.WaitUntil) c_int {
    const timer: std.Io.Timestamp = .now(lp.io, .boot);
    // The tick that finishes the document also makes the challenge's probe
    // timers due. Returning on that same turn leaves the cookie half-written
    // until the caller pumps, and the edge then rejects the later calls.
    var settle_deadline_ms: ?u32 = null;
    while (true) {
        const elapsed: u32 = @intCast(timer.untilNow(lp.io, .boot).toMilliseconds());
        if (elapsed >= timeout_ms) return fail(rt, LP_ERR_TIMEOUT, "navigation timeout");
        const budget = @min(timeout_ms - elapsed, 50);

        const navigated = rt.session.processQueuedNavigation() catch |err| {
            return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
        };
        rt.session.processDestroyQueues();
        rt.browser.runMacrotasks() catch |err| {
            return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
        };
        _ = rt.browser.http_client.tick(budget) catch |err| {
            return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
        };

        const page = rt.session.pendingOrLivePage(frame_id) orelse {
            return fail(rt, LP_ERR_NAVIGATE, "page gone");
        };
        if (page.replaces != null) {
            settle_deadline_ms = null;
            continue;
        }
        if (page.frame._last_navigate_error != null) {
            return fail(rt, LP_ERR_NAVIGATE, "navigation failed");
        }

        const load_met: bool = switch (until) {
            .domcontentloaded => page.frame._load_state == .load or page.frame._load_state == .complete,
            .load => page.frame._load_state == .complete,
            .networkalmostidle => page.frame._notified_network_almost_idle == .done,
            .networkidle => page.frame._notified_network_idle == .done,
            .done => page.frame._load_state == .complete,
        };
        if (!load_met) {
            settle_deadline_ms = null;
            continue;
        }
        if (navigated) {
            settle_deadline_ms = null;
            continue;
        }

        if (settle_deadline_ms == null) settle_deadline_ms = elapsed + 2500;
        // The skin request is submitted only after the probe cookie exists.
        // Keep ticking until the edge answers, otherwise the next call races it.
        if (rt.browser.skin_inflight and elapsed < settle_deadline_ms.? + 4000) continue;
        if (elapsed < settle_deadline_ms.?) {
            if (rt.browser.msToNextTask()) |ms| {
                if (ms <= 1200) continue;
            }
        }
        // A probe task can queue location.replace without the loop seeing it
        // until the next iteration. Follow that navigation before returning.
        const follow = rt.session.processQueuedNavigation() catch |err| {
            return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
        };
        if (follow) {
            settle_deadline_ms = null;
            continue;
        }

        if (until == .done or until == .networkidle or until == .networkalmostidle) {
            var runner = rt.session.runner(.{});
            runner.waitForFrame(frame_id, timeout_ms - elapsed, .{ .until = until }) catch |err| {
                if (err == error.Timeout) return fail(rt, LP_ERR_TIMEOUT, "navigation timeout");
                return fail(rt, LP_ERR_NAVIGATE, @errorName(err));
            };
        }
        reclaimHeap(rt, .moderate);
        return LP_OK;
    }
}

export fn lp_goto(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    return lp_goto_ex(rt, ptr, len, 0, 0);
}

export fn lp_goto_ex(rt: ?*Runtime, ptr: [*]const u8, len: usize, timeout_ms: u32, wait_until: c_int) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const url = slice(ptr, len);
    if (url.len == 0) return fail(runtime, LP_ERR_INVALID, "empty url");

    const url_z = runtime.allocator.dupeZ(u8, url) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    defer runtime.allocator.free(url_z);

    const handle = currentPage(runtime) orelse blk: {
        const created = runtime.session.createPage() catch |err| {
            return fail(runtime, LP_ERR_NAVIGATE, @errorName(err));
        };
        runtime.page = created;
        runtime.frame_id = null;
        break :blk created;
    };
    runtime.frame_id = null;
    const ms = if (timeout_ms == 0) runtime.wait_ms else timeout_ms;
    return navigateHandle(runtime, handle, url_z, ms, waitUntilFromInt(wait_until));
}

export fn lp_wait_script(rt: ?*Runtime, ptr: [*]const u8, len: usize, timeout_ms: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const handle = currentPage(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const src = slice(ptr, len);
    if (src.len == 0) return fail(runtime, LP_ERR_INVALID, "empty wait script");

    const src_z = runtime.allocator.dupeZ(u8, src) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    defer runtime.allocator.free(src_z);

    const ms = if (timeout_ms == 0) runtime.wait_ms else timeout_ms;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    var runner = runtime.session.runner(.{});
    runner.waitForScript(frame._frame_id, src_z, ms) catch |err| {
        _ = handle;
        return switch (err) {
            error.Timeout => fail(runtime, LP_ERR_TIMEOUT, "wait script timeout"),
            error.ScriptError => fail(runtime, LP_ERR_EVAL, "wait script error"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    return LP_OK;
}

export fn lp_wait_selector(rt: ?*Runtime, ptr: [*]const u8, len: usize, timeout_ms: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    if (sel.len == 0) return fail(runtime, LP_ERR_INVALID, "empty selector");
    const sel_z = runtime.allocator.dupeZ(u8, sel) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    defer runtime.allocator.free(sel_z);
    const ms = if (timeout_ms == 0) runtime.wait_ms else timeout_ms;
    _ = lp.actions.waitForSelector(sel_z, ms, frame._frame_id, runtime.session) catch |err| {
        return switch (err) {
            error.Timeout => fail(runtime, LP_ERR_TIMEOUT, "wait selector timeout"),
            error.InvalidSelector => fail(runtime, LP_ERR_INVALID, "invalid selector"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    return LP_OK;
}

export fn lp_click(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    if (sel.len == 0) return fail(runtime, LP_ERR_INVALID, "empty selector");
    const node = resolveNode(frame, sel) catch |err| {
        return switch (err) {
            error.SelectorNotFound => fail(runtime, LP_ERR_INVALID, "selector not found"),
            error.InvalidSelector => fail(runtime, LP_ERR_INVALID, "invalid selector"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    lp.actions.click(node, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_fill(rt: ?*Runtime, sptr: [*]const u8, slen: usize, tptr: [*]const u8, tlen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(sptr, slen);
    if (sel.len == 0) return fail(runtime, LP_ERR_INVALID, "empty selector");
    const node = resolveNode(frame, sel) catch |err| {
        return switch (err) {
            error.SelectorNotFound => fail(runtime, LP_ERR_INVALID, "selector not found"),
            error.InvalidSelector => fail(runtime, LP_ERR_INVALID, "invalid selector"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    lp.actions.fill(node, slice(tptr, tlen), frame) catch |err| {
        return switch (err) {
            error.InvalidNodeType => fail(runtime, LP_ERR_INVALID, "element is not fillable"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    afterAction(runtime, frame);
    return LP_OK;
}

fn mapActionNode(runtime: *Runtime, sel: []const u8) !*lp.Node {
    const frame = currentFrame(runtime) orelse return error.NoPage;
    if (sel.len == 0) return error.InvalidSelector;
    return resolveNode(frame, sel);
}

export fn lp_hover(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const node = mapActionNode(runtime, slice(ptr, len)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    lp.actions.hover(node, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_scroll(rt: ?*Runtime, ptr: [*]const u8, len: usize, x: i32, y: i32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    var node: ?*lp.Node = null;
    if (len > 0) {
        node = mapActionNode(runtime, slice(ptr, len)) catch |err| {
            return mapNodeErr(runtime, err);
        };
    }
    lp.actions.scroll(node, x, y, frame) catch |err| {
        return switch (err) {
            error.InvalidNodeType => fail(runtime, LP_ERR_INVALID, "element is not scrollable"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_scroll_into_view(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const node = mapActionNode(runtime, slice(ptr, len)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    lp.actions.scrollIntoView(node, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_select(rt: ?*Runtime, sptr: [*]const u8, slen: usize, vptr: [*]const u8, vlen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const node = mapActionNode(runtime, slice(sptr, slen)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    lp.actions.selectOption(node, slice(vptr, vlen), frame) catch |err| {
        return switch (err) {
            error.InvalidNodeType => fail(runtime, LP_ERR_INVALID, "element is not a select"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_check(rt: ?*Runtime, ptr: [*]const u8, len: usize, checked: c_int) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const node = mapActionNode(runtime, slice(ptr, len)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    lp.actions.setChecked(node, checked != 0, frame) catch |err| {
        return switch (err) {
            error.InvalidNodeType => fail(runtime, LP_ERR_INVALID, "element is not a checkbox/radio"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_set_files(rt: ?*Runtime, sptr: [*]const u8, slen: usize, pptr: [*]const u8, plen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const node = mapActionNode(runtime, slice(sptr, slen)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    const parsed = std.json.parseFromSlice([]const []const u8, runtime.allocator, slice(pptr, plen), .{}) catch {
        return fail(runtime, LP_ERR_INVALID, "files must be a json string array");
    };
    defer parsed.deinit();
    lp.actions.setFilesFromPaths(node, parsed.value, frame) catch |err| {
        return switch (err) {
            error.InvalidNodeType => fail(runtime, LP_ERR_INVALID, "element is not a file input"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    afterAction(runtime, frame);
    return LP_OK;
}

export fn lp_set_dialog(rt: ?*Runtime, accept: c_int, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.dialog_accept = accept != 0;
    if (runtime.dialog_prompt) |old| runtime.allocator.free(old);
    runtime.dialog_prompt = if (len == 0) null else runtime.allocator.dupe(u8, slice(ptr, len)) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    runtime.dialog_armed = true;
    if (!runtime.dialog_bound) {
        runtime.notification.register(.javascript_dialog_opening, runtime, onDialogOpening) catch {
            return fail(runtime, LP_ERR_INTERNAL, "dialog listener");
        };
        runtime.dialog_bound = true;
    }
    return LP_OK;
}

export fn lp_drag(rt: ?*Runtime, fptr: [*]const u8, flen: usize, tptr: [*]const u8, tlen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const from = mapActionNode(runtime, slice(fptr, flen)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    const to = mapActionNode(runtime, slice(tptr, tlen)) catch |err| {
        return mapNodeErr(runtime, err);
    };
    lp.actions.drag(from, to, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    afterAction(runtime, frame);
    return LP_OK;
}

fn mapNodeErr(runtime: *Runtime, err: anyerror) c_int {
    return switch (err) {
        error.NoPage => fail(runtime, LP_ERR_NO_PAGE, "no page"),
        error.SelectorNotFound => fail(runtime, LP_ERR_INVALID, "selector not found"),
        error.InvalidSelector => fail(runtime, LP_ERR_INVALID, "invalid selector"),
        else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
    };
}

export fn lp_press(rt: ?*Runtime, kptr: [*]const u8, klen: usize, sptr: [*]const u8, slen: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const key = slice(kptr, klen);
    if (key.len == 0) return fail(runtime, LP_ERR_INVALID, "empty key");
    var node: ?*Node = null;
    if (slen > 0) {
        node = resolveNode(frame, slice(sptr, slen)) catch |err| {
            return switch (err) {
                error.SelectorNotFound => fail(runtime, LP_ERR_INVALID, "selector not found"),
                error.InvalidSelector => fail(runtime, LP_ERR_INVALID, "invalid selector"),
                else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
            };
        };
    }
    lp.actions.press(node, key, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    afterAction(runtime, frame);
    return LP_OK;
}

fn applyMouse(frame: *lp.Frame, typ: c_int, x: f64, y: f64, selector: ?[]const u8) !void {
    const input = lp.Frame.user_input;
    if (selector) |sel| {
        switch (typ) {
            0 => try input.triggerMouseMoveSelector(frame, sel, x, y),
            1 => try input.triggerMousePressSelector(frame, sel, x, y, input.mouse_button.main),
            2 => try input.triggerMouseReleaseSelector(frame, sel, x, y, input.mouse_button.main, 1),
            else => return error.InvalidMouseType,
        }
        return;
    }
    switch (typ) {
        0 => try input.triggerMouseMove(frame, x, y),
        1 => try input.triggerMousePress(frame, x, y, input.mouse_button.main),
        2 => try input.triggerMouseRelease(frame, x, y, input.mouse_button.main, 1),
        else => return error.InvalidMouseType,
    }
}

export fn lp_mouse_event(rt: ?*Runtime, typ: c_int, x: f64, y: f64) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    applyMouse(frame, typ, x, y, null) catch |err| {
        if (err == error.InvalidMouseType) return fail(runtime, LP_ERR_INVALID, "mouse type must be 0/1/2");
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    return LP_OK;
}

export fn lp_mouse_selector(rt: ?*Runtime, typ: c_int, x: f64, y: f64, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    if (sel.len == 0) return fail(runtime, LP_ERR_INVALID, "empty selector");
    applyMouse(frame, typ, x, y, sel) catch |err| {
        return switch (err) {
            error.InvalidMouseType => fail(runtime, LP_ERR_INVALID, "mouse type must be 0/1/2"),
            error.SelectorNotFound => fail(runtime, LP_ERR_INVALID, "selector not found"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    return LP_OK;
}

export fn lp_set_load_resources(rt: ?*Runtime, image: c_int, iframe: c_int, worker: c_int, stylesheet: c_int) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.session.load_resources = .{
        .image = image != 0,
        .iframe = iframe != 0,
        .worker = worker != 0,
        .stylesheet = stylesheet != 0,
    };
    return LP_OK;
}

export fn lp_gc(rt: ?*Runtime) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    reclaimHeap(runtime, .critical);
    return LP_OK;
}

export fn lp_heap_stats(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const s = runtime.browser.env.isolate.getHeapStatistics();
    var buf: [384]u8 = undefined;
    const text = std.fmt.bufPrint(
        &buf,
        "{{\"used\":{d},\"total\":{d},\"limit\":{d},\"physical\":{d},\"external\":{d},\"malloced\":{d},\"rss\":{d}}}",
        .{
            s.used_heap_size,
            s.total_heap_size,
            s.heap_size_limit,
            s.total_physical_size,
            s.external_memory,
            s.malloced_memory,
            selfRssBytes(),
        },
    ) catch {
        return fail(runtime, LP_ERR_INTERNAL, "heap stats");
    };
    out.* = ownSlice(runtime.allocator, text) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_pump(rt: ?*Runtime, ms: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    // waitForScript only resolves a top page. A child frame id is not one,
    // so pumping while an iframe is selected used to fail FrameNotFound.
    while (frame.parent) |parent| frame = parent;
    const wait_ms = if (ms == 0) 1 else ms;

    var buf: [64]u8 = undefined;
    const deadline = lp.datetime.milliTimestamp(.real) + wait_ms;
    const src = std.fmt.bufPrintZ(&buf, "Date.now()>={d}", .{deadline}) catch {
        return fail(runtime, LP_ERR_INTERNAL, "pump fmt");
    };

    var runner = runtime.session.runner(.{});
    runner.waitForScript(frame._frame_id, src, wait_ms + 50) catch |err| {
        return switch (err) {
            error.Timeout => LP_OK,
            error.ScriptError => fail(runtime, LP_ERR_EVAL, "pump script error"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    return LP_OK;
}

fn evalExport(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf, as_json: bool) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const src = slice(ptr, len);
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const text = evalInFrame(runtime, frame, src, as_json) catch |err| {
        return switch (err) {
            error.Timeout => fail(runtime, LP_ERR_TIMEOUT, "eval promise timeout"),
            error.EvalFailed => fail(runtime, LP_ERR_EVAL, if (runtime.last_error[0] == 0) "eval failed" else std.mem.sliceTo(&runtime.last_error, 0)),
            else => fail(runtime, LP_ERR_EVAL, @errorName(err)),
        };
    };
    defer runtime.allocator.free(text);
    out.* = ownSlice(runtime.allocator, text) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    if (src.len > 32 * 1024) {
        reclaimHeap(runtime, .moderate);
    }
    return LP_OK;
}

export fn lp_eval(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf) c_int {
    return evalExport(rt, ptr, len, out, false);
}

export fn lp_eval_json(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf) c_int {
    return evalExport(rt, ptr, len, out, true);
}

export fn lp_html(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");

    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    lp.dump.root(frame.document, .{}, &aw.writer, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_url(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    out.* = ownSlice(runtime.allocator, frame.url) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_new_page(rt: ?*Runtime) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const handle = runtime.session.createPage() catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    runtime.page = handle;
    runtime.frame_id = null;
    bindInject(runtime);
    return LP_OK;
}

export fn lp_page_count(rt: ?*Runtime) c_int {
    const runtime = rt orelse return 0;
    return @intCast(countLivePages(runtime));
}

export fn lp_set_page(rt: ?*Runtime, index: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const page = pageAt(runtime, index) orelse return fail(runtime, LP_ERR_NO_PAGE, "page index out of range");
    runtime.page = .{ .session = runtime.session, .frame_id = page.frame._frame_id };
    runtime.frame_id = null;
    return LP_OK;
}

export fn lp_close_page(rt: ?*Runtime) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const handle = currentPage(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    handle.close();
    reclaimNative(runtime);
    runtime.page = runtime.session.primaryPage();
    runtime.frame_id = null;
    return LP_OK;
}

export fn lp_pages(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    aw.writer.writeByte('[') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    var first = true;
    var i: u32 = 0;
    for (livePages(runtime)) |page| {
        if (page.replaces != null) continue;
        if (!first) aw.writer.writeByte(',') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
        first = false;
        aw.writer.writeByte('{') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
        aw.writer.print("\"index\":{d},\"id\":{d},\"url\":", .{ i, page.frame._frame_id }) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
        std.json.Stringify.value(page.frame.url, .{}, &aw.writer) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
        aw.writer.writeByte('}') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
        i += 1;
    }
    aw.writer.writeByte(']') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_frames(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const handle = currentPage(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const page = handle.page() orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    aw.writer.writeByte('[') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    var first = true;
    writeFrameJson(&aw.writer, &page.frame, null, &first) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    for (page.popups.items) |popup| {
        writeFrameJson(&aw.writer, popup, page.frame._frame_id, &first) catch |err| {
            return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
        };
    }
    aw.writer.writeByte(']') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_set_frame(rt: ?*Runtime, frame_id: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    if (frame_id == 0) {
        runtime.frame_id = null;
        return LP_OK;
    }
    if (runtime.session.findFrameByFrameId(frame_id) == null) {
        return fail(runtime, LP_ERR_NO_PAGE, "frame not found");
    }
    runtime.frame_id = frame_id;
    return LP_OK;
}

export fn lp_frame_selector(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    if (sel.len == 0) {
        runtime.frame_id = null;
        return LP_OK;
    }
    const el = (Selector.querySelector(frame.document.asNode(), sel, frame) catch {
        return fail(runtime, LP_ERR_INVALID, "invalid selector");
    }) orelse return fail(runtime, LP_ERR_INVALID, "selector not found");
    const iframe = el.is(Element.Html.IFrame) orelse {
        return fail(runtime, LP_ERR_INVALID, "selector is not an iframe");
    };
    const win = iframe._window orelse return fail(runtime, LP_ERR_NO_PAGE, "iframe has no document");
    runtime.frame_id = win._frame._frame_id;
    return LP_OK;
}

export fn lp_observe_requests(rt: ?*Runtime, on: c_int) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    if (on != 0) {
        observeOn(runtime) catch |err| {
            return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
        };
    } else {
        observeOff(runtime);
    }
    return LP_OK;
}

export fn lp_requests(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    embed_trace.writeSimpleRequests(&runtime.observed, &aw.writer) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_request(rt: ?*Runtime, id: u32, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    embed_trace.writeOneRequest(&runtime.observed, id, &aw.writer) catch |err| switch (err) {
        error.RequestNotFound => {
            runtime.browser.http_client.hooks.ensure(runtime.browser.http_client.allocator);
            runtime.browser.http_client.hooks.writeOne(&runtime.browser.http_client, id, &aw.writer) catch |hook_err| {
                return mapHookErr(runtime, hook_err);
            };
        },
        else => return fail(runtime, LP_ERR_INTERNAL, "oom"),
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_trace_enable(rt: ?*Runtime) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.observed.on = true;
    observeOn(runtime) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    bindTraceSink(runtime);
    return LP_OK;
}

export fn lp_trace_disable(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    runtime.observed.on = false;
    unbindTraceSink(runtime);
    return LP_OK;
}

export fn lp_trace_clear(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    embed_trace.clear(&runtime.observed, runtime.allocator);
    return LP_OK;
}

fn waitTraceMedia(runtime: *Runtime, frame: *lp.Frame) void {
    if (!runtime.observed.on) return;
    const start = lp.datetime.milliTimestamp(.real);
    while (embed_trace.hasPendingMedia(&runtime.observed)) {
        if (lp.datetime.milliTimestamp(.real) - start >= 15_000) break;
        var buf: [64]u8 = undefined;
        const slice_ms: u32 = 250;
        const deadline = lp.datetime.milliTimestamp(.real) + slice_ms;
        const src = std.fmt.bufPrintZ(&buf, "Date.now()>={d}", .{deadline}) catch break;
        var runner = runtime.session.runner(.{});
        runner.waitForScript(frame._frame_id, src, slice_ms + 50) catch {};
    }
}

export fn lp_trace_dump(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    if (currentFrame(runtime)) |frame| {
        waitTraceMedia(runtime, frame);
        embed_trace.snapshotPage(&runtime.observed, runtime.allocator, frame);
    }
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    embed_trace.dump(&runtime.observed, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_trace_dump_dir(rt: ?*Runtime, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const dir = slice(ptr, len);
    if (dir.len == 0) return fail(runtime, LP_ERR_INVALID, "empty dump dir");
    if (currentFrame(runtime)) |frame| {
        waitTraceMedia(runtime, frame);
        embed_trace.snapshotPage(&runtime.observed, runtime.allocator, frame);
    }
    embed_trace.dumpToDir(&runtime.observed, dir) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    return LP_OK;
}

export fn lp_clear_requests(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    freeObserved(runtime);
    return LP_OK;
}

export fn lp_images(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const json = lp.capture.listJson(runtime.allocator, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    defer runtime.allocator.free(json);
    out.* = ownSlice(runtime.allocator, json) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

fn mapHookErr(runtime: *Runtime, err: anyerror) c_int {
    return switch (err) {
        error.RequestNotFound => fail(runtime, LP_ERR_NOT_FOUND, "request not found"),
        error.InvalidParams => fail(runtime, LP_ERR_INVALID, "invalid hook json"),
        error.OutOfMemory => fail(runtime, LP_ERR_INTERNAL, "oom"),
        else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
    };
}

export fn lp_hook_add(rt: ?*Runtime, ptr: [*]const u8, len: usize, out_id: *u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const json = slice(ptr, len);
    if (json.len == 0) return fail(runtime, LP_ERR_INVALID, "empty hook json");
    runtime.browser.http_client.hooks.ensure(runtime.browser.http_client.allocator);
    const id = runtime.browser.http_client.hooks.addJson(json) catch |err| {
        return mapHookErr(runtime, err);
    };
    observeOn(runtime) catch {};
    out_id.* = id;
    return LP_OK;
}

export fn lp_hook_clear(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    runtime.browser.http_client.hooks.clear();
    return LP_OK;
}

export fn lp_hooks(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    runtime.browser.http_client.hooks.writeRules(&aw.writer) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_hook_pending(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    runtime.browser.http_client.hooks.writePending(&runtime.browser.http_client, &aw.writer) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_hook_hits(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    runtime.browser.http_client.hooks.writeHits(&aw.writer) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_hook_continue(rt: ?*Runtime, id: u32, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.browser.http_client.hooks.continueId(&runtime.browser.http_client, id, slice(ptr, len)) catch |err| {
        return mapHookErr(runtime, err);
    };
    return LP_OK;
}

export fn lp_hook_fulfill(rt: ?*Runtime, id: u32, ptr: [*]const u8, len: usize) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.browser.http_client.hooks.fulfillId(&runtime.browser.http_client, id, slice(ptr, len)) catch |err| {
        return mapHookErr(runtime, err);
    };
    return LP_OK;
}

export fn lp_hook_fail(rt: ?*Runtime, id: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    runtime.browser.http_client.hooks.failId(&runtime.browser.http_client, id) catch |err| {
        return mapHookErr(runtime, err);
    };
    return LP_OK;
}

export fn lp_image_bytes(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    if (sel.len == 0) return fail(runtime, LP_ERR_INVALID, "empty selector");
    const bytes = lp.capture.imageBytes(runtime.allocator, frame, sel) catch |err| {
        return switch (err) {
            error.NotFound => fail(runtime, LP_ERR_NOT_FOUND, "selector not found"),
            error.NoPixels => fail(runtime, LP_ERR_NOT_FOUND, "no image bytes"),
            error.InvalidClip => fail(runtime, LP_ERR_INVALID, "cannot capture element"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    defer runtime.allocator.free(bytes);
    out.* = ownSlice(runtime.allocator, bytes) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_medias(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const json = lp.capture.listMediaJson(runtime.allocator, frame) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    defer runtime.allocator.free(json);
    out.* = ownSlice(runtime.allocator, json) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

fn exportMedia(rt: ?*Runtime, ptr: [*]const u8, len: usize, full: bool, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    const bytes = (if (full)
        lp.capture.mediaFile(runtime.allocator, frame, sel)
    else
        lp.capture.mediaBytes(runtime.allocator, frame, sel)) catch |err| {
        return switch (err) {
            error.NotFound => fail(runtime, LP_ERR_NOT_FOUND, "selector not found"),
            error.NoPixels => fail(runtime, LP_ERR_NOT_FOUND, "no media bytes"),
            error.FetchFailed => fail(runtime, LP_ERR_INTERNAL, "media fetch failed"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    defer runtime.allocator.free(bytes);
    out.* = ownSlice(runtime.allocator, bytes) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_media_bytes(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf) c_int {
    return exportMedia(rt, ptr, len, false, out);
}

export fn lp_media_file(rt: ?*Runtime, ptr: [*]const u8, len: usize, out: *LpBuf) c_int {
    return exportMedia(rt, ptr, len, true, out);
}

export fn lp_fetch(rt: ?*Runtime, ptr: [*]const u8, len: usize, timeout_ms: u32, max_bytes: u32, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const url = slice(ptr, len);
    if (url.len == 0) return fail(runtime, LP_ERR_INVALID, "empty url");
    const bytes = lp.capture.fetchUrl(runtime.allocator, frame, url, .{
        .timeout_ms = timeout_ms,
        .max_bytes = if (max_bytes == 0) 64 * 1024 * 1024 else max_bytes,
    }) catch |err| {
        return switch (err) {
            error.InvalidUrl => fail(runtime, LP_ERR_INVALID, "url must be http(s) or data:"),
            error.NoPixels => fail(runtime, LP_ERR_NOT_FOUND, "empty response"),
            error.FetchFailed => fail(runtime, LP_ERR_INTERNAL, "fetch failed"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    defer runtime.allocator.free(bytes);
    out.* = ownSlice(runtime.allocator, bytes) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_download(rt: ?*Runtime, uptr: [*]const u8, ulen: usize, pptr: [*]const u8, plen: usize, timeout_ms: u32) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const url = slice(uptr, ulen);
    const path = slice(pptr, plen);
    if (url.len == 0) return fail(runtime, LP_ERR_INVALID, "empty url");
    if (path.len == 0) return fail(runtime, LP_ERR_INVALID, "empty path");
    lp.capture.downloadUrl(frame, url, path, timeout_ms) catch |err| {
        return switch (err) {
            error.InvalidUrl => fail(runtime, LP_ERR_INVALID, "url must be http(s) or data:"),
            error.NoPixels => fail(runtime, LP_ERR_NOT_FOUND, "empty response"),
            error.FetchFailed => fail(runtime, LP_ERR_INTERNAL, "download failed"),
            error.WriteFailed => fail(runtime, LP_ERR_INTERNAL, "write failed"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    return LP_OK;
}

fn parseMethod(name: []const u8) lp.HttpClient.Method {
    if (std.ascii.eqlIgnoreCase(name, "POST")) return .POST;
    if (std.ascii.eqlIgnoreCase(name, "PUT")) return .PUT;
    if (std.ascii.eqlIgnoreCase(name, "DELETE")) return .DELETE;
    if (std.ascii.eqlIgnoreCase(name, "HEAD")) return .HEAD;
    if (std.ascii.eqlIgnoreCase(name, "OPTIONS")) return .OPTIONS;
    if (std.ascii.eqlIgnoreCase(name, "PATCH")) return .PATCH;
    return .GET;
}

const HttpSync = struct {
    client: *lp.HttpClient,
    completion: union(enum) {
        in_progress: void,
        done: void,
        err: anyerror,
        shutdown: void,
    } = .in_progress,
    status: u16 = 0,
    url: []u8 = "",
    headers: std.ArrayList(struct { name: []u8, value: []u8 }) = .empty,
    body: std.ArrayList(u8) = .empty,
    arena: ?*lp.Arena = null,
    allocator: std.mem.Allocator,

    fn headerCallback(transfer: *lp.HttpClient.Transfer) anyerror!lp.HttpClient.Transfer.HeaderResult {
        const self: *HttpSync = @ptrCast(@alignCast(transfer.req.ctx));
        self.status = transfer.responseStatus() orelse 0;
        const raw_url = if (transfer.res.header) |h| std.mem.span(h.url) else transfer.req.url;
        if (self.allocator.dupe(u8, raw_url)) |u| {
            if (self.url.len > 0) self.allocator.free(self.url);
            self.url = u;
        } else |_| {}
        var it = transfer.responseHeaderIterator();
        while (it.next()) |hdr| {
            const name = self.allocator.dupe(u8, hdr.name) catch continue;
            const value = self.allocator.dupe(u8, hdr.value) catch {
                self.allocator.free(name);
                continue;
            };
            self.headers.append(self.allocator, .{ .name = name, .value = value }) catch {
                self.allocator.free(name);
                self.allocator.free(value);
            };
        }
        return .proceed;
    }

    fn dataCallback(transfer: *lp.HttpClient.Transfer, data: []const u8) anyerror!void {
        const self: *HttpSync = @ptrCast(@alignCast(transfer.req.ctx));
        const alloc = try self.bodyAllocator();
        const room = 64 * 1024 * 1024;
        if (self.body.items.len >= room) return;
        const take = data[0..@min(data.len, room - self.body.items.len)];
        try self.body.appendSlice(alloc, take);
    }

    fn bodyAllocator(self: *HttpSync) !std.mem.Allocator {
        if (self.arena) |arena| return arena.allocator();
        const arena = try self.client.arena_pool.acquire(.large, "lp_http.body");
        self.arena = arena;
        return arena.allocator();
    }

    fn doneCallback(ctx: *anyopaque) anyerror!void {
        const self: *HttpSync = @ptrCast(@alignCast(ctx));
        self.completion = .done;
    }

    fn errorCallback(ctx: *anyopaque, err: anyerror) void {
        const self: *HttpSync = @ptrCast(@alignCast(ctx));
        self.completion = .{ .err = err };
    }

    fn shutdownCallback(ctx: *anyopaque) void {
        const self: *HttpSync = @ptrCast(@alignCast(ctx));
        self.completion = .shutdown;
    }

    fn deinit(self: *HttpSync) void {
        if (self.url.len > 0) self.allocator.free(self.url);
        for (self.headers.items) |h| {
            self.allocator.free(h.name);
            self.allocator.free(h.value);
        }
        self.headers.deinit(self.allocator);
        if (self.arena) |arena| arena.release();
    }
};

fn writeNavJson(frame: *lp.Frame, w: *std.Io.Writer) !void {
    const meta = frame.httpMetadata();
    const status = meta.status orelse 0;
    try w.writeAll("{\"ok\":");
    try w.writeAll(if (status >= 200 and status < 400) "true" else "false");
    try w.print(",\"status\":{d},\"url\":", .{status});
    try std.json.Stringify.value(meta.url, .{}, w);
    try w.writeAll(",\"headers\":[");
    for (meta.headers, 0..) |h, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("[");
        try std.json.Stringify.value(h.name, .{}, w);
        try w.writeByte(',');
        try std.json.Stringify.value(h.value, .{}, w);
        try w.writeByte(']');
    }
    try w.writeAll("]}");
}

fn freeDownloads(rt: *Runtime) void {
    for (rt.downloads.items) |d| {
        rt.allocator.free(d.guid);
        rt.allocator.free(d.url);
        rt.allocator.free(d.filename);
        rt.allocator.free(d.path);
    }
    rt.downloads.clearRetainingCapacity();
}

fn onDownloadWillBegin(ctx: *anyopaque, msg: *const Notification.DownloadWillBegin) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    const guid = rt.allocator.dupe(u8, msg.guid) catch return;
    const url = rt.allocator.dupe(u8, msg.url) catch {
        rt.allocator.free(guid);
        return;
    };
    const filename = rt.allocator.dupe(u8, msg.suggested_filename) catch {
        rt.allocator.free(guid);
        rt.allocator.free(url);
        return;
    };
    const dir = rt.session.download_path orelse "";
    const name = if (rt.session.download_behavior == .allow_and_name) msg.guid else msg.suggested_filename;
    const path = std.fmt.allocPrint(rt.allocator, "{s}/{s}", .{ dir, name }) catch {
        rt.allocator.free(guid);
        rt.allocator.free(url);
        rt.allocator.free(filename);
        return;
    };
    rt.downloads.append(rt.allocator, .{
        .guid = guid,
        .url = url,
        .filename = filename,
        .path = path,
        .state = "in_progress",
    }) catch {
        rt.allocator.free(guid);
        rt.allocator.free(url);
        rt.allocator.free(filename);
        rt.allocator.free(path);
    };
}

fn onDownloadProgress(ctx: *anyopaque, msg: *const Notification.DownloadProgress) !void {
    const rt: *Runtime = @ptrCast(@alignCast(ctx));
    for (rt.downloads.items) |*d| {
        if (std.mem.eql(u8, d.guid, msg.guid)) {
            d.received = msg.received_bytes;
            d.total = msg.total_bytes;
            d.state = switch (msg.state) {
                .in_progress => "in_progress",
                .completed => "completed",
                .canceled => "canceled",
            };
            return;
        }
    }
}

export fn lp_http(rt: ?*Runtime, ptr: [*]const u8, len: usize, out_meta: *LpBuf, out_body: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const parsed = std.json.parseFromSlice(std.json.Value, runtime.allocator, slice(ptr, len), .{}) catch {
        return fail(runtime, LP_ERR_INVALID, "http json");
    };
    defer parsed.deinit();
    if (parsed.value != .object) return fail(runtime, LP_ERR_INVALID, "http json object");
    const obj = parsed.value.object;
    const url_v = obj.get("url") orelse return fail(runtime, LP_ERR_INVALID, "missing url");
    if (url_v != .string or url_v.string.len == 0) return fail(runtime, LP_ERR_INVALID, "empty url");
    const method_s = if (obj.get("method")) |m| switch (m) {
        .string => |s| s,
        else => "GET",
    } else "GET";
    var body_owned: ?[]u8 = null;
    defer if (body_owned) |b| runtime.allocator.free(b);
    const body_s: ?[]const u8 = blk: {
        if (obj.get("body_b64")) |b| {
            if (b == .string and b.string.len > 0) {
                const decoder = std.base64.standard.Decoder;
                const n = decoder.calcSizeForSlice(b.string) catch {
                    return fail(runtime, LP_ERR_INVALID, "body_b64");
                };
                const buf = runtime.allocator.alloc(u8, n) catch {
                    return fail(runtime, LP_ERR_INTERNAL, "oom");
                };
                decoder.decode(buf, b.string) catch {
                    runtime.allocator.free(buf);
                    return fail(runtime, LP_ERR_INVALID, "body_b64");
                };
                body_owned = buf;
                break :blk buf;
            }
        }
        if (obj.get("body")) |b| switch (b) {
            .string => |s| break :blk s,
            else => {},
        };
        break :blk null;
    };
    const timeout: u32 = if (obj.get("timeout_ms")) |t| switch (t) {
        .integer => |n| @intCast(@max(0, n)),
        else => runtime.wait_ms,
    } else runtime.wait_ms;

    const url_z = runtime.allocator.dupeZ(u8, url_v.string) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    defer runtime.allocator.free(url_z);

    const hb = &runtime.browser.http_client.heartbeat;
    hb.enterWait();
    defer hb.exitWait();

    const transfer = runtime.browser.http_client.newRequest(.{
        .url = url_z,
        .method = parseMethod(method_s),
        .body = body_s,
        .origin = null,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .fetch,
        .timeout_ms = if (timeout == 0) runtime.wait_ms else timeout,
        .cookie_origin = .{ .url = url_z },
        .notification = runtime.notification,
        .shutdown_callback = lp.HttpClient.noopShutdown,
    }, null) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    transfer.cookie_jar = &runtime.session.cookie_jar;

    if (obj.get("headers")) |headers| {
        switch (headers) {
            .object => {
                var it = headers.object.iterator();
                while (it.next()) |ent| {
                    if (ent.value_ptr.* == .string) {
                        transfer.setHeader(ent.key_ptr.*, ent.value_ptr.string, .{}) catch {};
                    }
                }
            },
            .array => {
                for (headers.array.items) |item| {
                    if (item != .array or item.array.items.len < 2) continue;
                    const n = item.array.items[0];
                    const v = item.array.items[1];
                    if (n == .string and v == .string) {
                        transfer.setHeader(n.string, v.string, .{}) catch {};
                    }
                }
            },
            else => {},
        }
    }

    var sync = HttpSync{ .client = &runtime.browser.http_client, .allocator = runtime.allocator };
    defer sync.deinit();
    transfer.req.sync = true;
    transfer.req.ctx = &sync;
    transfer.req.header_callback = HttpSync.headerCallback;
    transfer.req.data_callback = HttpSync.dataCallback;
    transfer.req.done_callback = HttpSync.doneCallback;
    transfer.req.error_callback = HttpSync.errorCallback;
    transfer.req.shutdown_callback = HttpSync.shutdownCallback;

    transfer.submit() catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };

    const timer: std.Io.Timestamp = .now(lp.io, .boot);
    const budget = if (timeout == 0) runtime.wait_ms else timeout;
    while (sync.completion == .in_progress) {
        const elapsed: u32 = @intCast(timer.untilNow(lp.io, .boot).toMilliseconds());
        if (elapsed >= budget) {
            transfer.abort(error.Timeout);
            runtime.browser.http_client.flushDeferredDocuments();
            return fail(runtime, LP_ERR_TIMEOUT, "http timeout");
        }
        runtime.browser.http_client.tickSync(200) catch |err| {
            if (sync.completion == .in_progress) transfer.abort(err);
            runtime.browser.http_client.flushDeferredDocuments();
            return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
        };
    }
    runtime.browser.http_client.flushDeferredDocuments();

    switch (sync.completion) {
        .err => |e| return fail(runtime, LP_ERR_INTERNAL, @errorName(e)),
        .in_progress => return fail(runtime, LP_ERR_INTERNAL, "http incomplete"),
        .done, .shutdown => {},
    }

    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    const final_url = if (sync.url.len > 0) sync.url else url_v.string;
    aw.writer.writeAll("{\"ok\":") catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    const ok = sync.status >= 200 and sync.status < 400;
    aw.writer.writeAll(if (ok) "true" else "false") catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    aw.writer.print(",\"status\":{d},\"url\":", .{sync.status}) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    std.json.Stringify.value(final_url, .{}, &aw.writer) catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    aw.writer.writeAll(",\"headers\":[") catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    for (sync.headers.items, 0..) |h, i| {
        if (i > 0) aw.writer.writeByte(',') catch {};
        aw.writer.writeAll("[") catch {};
        std.json.Stringify.value(h.name, .{}, &aw.writer) catch {};
        aw.writer.writeByte(',') catch {};
        std.json.Stringify.value(h.value, .{}, &aw.writer) catch {};
        aw.writer.writeByte(']') catch {};
    }
    aw.writer.writeAll("]}") catch return fail(runtime, LP_ERR_INTERNAL, "oom");

    out_meta.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    out_body.* = ownSlice(runtime.allocator, sync.body.items) catch {
        lp_buf_free(out_meta.*);
        out_meta.* = .{};
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    if (sync.body.items.len >= 1024 * 1024) trimNativeHeap();
    runtime.browser.flushArenaMemory();
    return LP_OK;
}

export fn lp_nav(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    writeNavJson(frame, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_set_download(rt: ?*Runtime, ptr: [*]const u8, len: usize, mode: c_int) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const path = slice(ptr, len);
    if (path.len == 0) {
        runtime.session.download_behavior = .deny;
        runtime.session.download_path = null;
        runtime.session.download_events_enabled = false;
        runtime.session.download_unique = false;
        return LP_OK;
    }
    runtime.session.download_path = runtime.session.arena.dupe(u8, path) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    runtime.session.download_events_enabled = true;
    runtime.session.download_unique = mode == 1;
    runtime.session.download_behavior = if (mode == 2) .allow_and_name else .allow;
    if (!runtime.download_bound) {
        runtime.notification.register(.download_will_begin, runtime, onDownloadWillBegin) catch {
            return fail(runtime, LP_ERR_INTERNAL, "download listener");
        };
        runtime.notification.register(.download_progress, runtime, onDownloadProgress) catch {
            return fail(runtime, LP_ERR_INTERNAL, "download listener");
        };
        runtime.download_bound = true;
    }
    return LP_OK;
}

export fn lp_downloads(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    aw.writer.writeByte('[') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    for (runtime.downloads.items, 0..) |d, i| {
        if (i > 0) aw.writer.writeByte(',') catch {};
        aw.writer.writeAll("{\"guid\":") catch {};
        std.json.Stringify.value(d.guid, .{}, &aw.writer) catch {};
        aw.writer.writeAll(",\"url\":") catch {};
        std.json.Stringify.value(d.url, .{}, &aw.writer) catch {};
        aw.writer.writeAll(",\"filename\":") catch {};
        std.json.Stringify.value(d.filename, .{}, &aw.writer) catch {};
        aw.writer.writeAll(",\"path\":") catch {};
        std.json.Stringify.value(d.path, .{}, &aw.writer) catch {};
        aw.writer.writeAll(",\"state\":") catch {};
        std.json.Stringify.value(d.state, .{}, &aw.writer) catch {};
        aw.writer.print(",\"received\":{d},\"total\":{d}}}", .{ d.received, d.total }) catch {};
    }
    aw.writer.writeByte(']') catch return fail(runtime, LP_ERR_INTERNAL, "oom");
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_streams(rt: ?*Runtime, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    var aw: std.Io.Writer.Allocating = .init(runtime.allocator);
    defer aw.deinit();
    embed_trace.writeStreams(&runtime.observed, &aw.writer) catch |err| {
        return fail(runtime, LP_ERR_INTERNAL, @errorName(err));
    };
    out.* = ownSlice(runtime.allocator, aw.written()) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_clear_streams(rt: ?*Runtime) c_int {
    const runtime = rt orelse return LP_ERR_INVALID;
    for (runtime.observed.streams.items) |s| embed_trace.freeStream(runtime.allocator, s);
    runtime.observed.streams.clearRetainingCapacity();
    return LP_OK;
}

export fn lp_capture(rt: ?*Runtime, ptr: [*]const u8, len: usize, x: f32, y: f32, w: f32, h: f32, out: *LpBuf) c_int {
    const runtime = require(rt) orelse return LP_ERR_INVALID;
    const frame = currentFrame(runtime) orelse return fail(runtime, LP_ERR_NO_PAGE, "no page");
    const sel = slice(ptr, len);
    const clip: lp.capture.Clip = .{ .x = x, .y = y, .width = w, .height = h };
    const png = lp.capture.capturePng(runtime.allocator, frame, if (sel.len == 0) null else sel, clip) catch |err| {
        return switch (err) {
            error.NotFound => fail(runtime, LP_ERR_NOT_FOUND, "selector not found"),
            error.NoPixels => fail(runtime, LP_ERR_NOT_FOUND, "no image in region"),
            error.InvalidClip => fail(runtime, LP_ERR_INVALID, "need selector or clip width/height"),
            else => fail(runtime, LP_ERR_INTERNAL, @errorName(err)),
        };
    };
    defer runtime.allocator.free(png);
    out.* = ownSlice(runtime.allocator, png) catch {
        return fail(runtime, LP_ERR_INTERNAL, "oom");
    };
    return LP_OK;
}

export fn lp_buf_free(buf: LpBuf) void {
    if (buf.len == 0) return;
    std.heap.c_allocator.free(buf.ptr[0..buf.len]);
}
