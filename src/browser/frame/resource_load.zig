// Copyright (C) 2023 - 2026 Lightpanda (Selecy SAS)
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

// Image sub-resources. The body is kept on the element (and the page URL
// cache) so one-shot captcha URLs can be exported without a second GET.

const std = @import("std");
const lp = @import("lightpanda");

const URL = @import("../URL.zig");
const Frame = @import("../Frame.zig");
const Factory = @import("../Factory.zig");
const Element = @import("../webapi/Element.zig");
const HttpClient = @import("../../network/HttpClient.zig");

const image_size = @import("../image_size.zig");

const log = lp.log;

// Asynchronous, unlike `Frame.loadExternalStylesheet`: nothing in the document
// depends on the result, so there's no reason to block the parser on it. The
// request does take a `_pending_loads` slot, so the window load event waits
// for it the way the HTML spec says it should.
pub fn image(frame: *Frame, img: *Element.Html.Image, src: []const u8) !void {
    const session = frame._session;

    // Fragment-parsed images (innerHTML, DOMParser, ...) may never be attached,
    // and may belong to another Document. Same call `loadExternalStylesheet`
    // makes. They still get the synthetic load the no-fetch path would have
    // given them, so the two modes agree.
    if (frame._parse_mode == .fragment) {
        return frame.queueLoad(Factory.protoOf(img));
    }

    const arena = try session.getArena(.small, "resource_load.image");
    defer arena.release();

    const resolved = URL.resolve(arena.allocator(), frame.base(), src, .{ .encoding = frame.charset }) catch |err| {
        // An unresolvable src fails the same way a 404 does, but without a
        // request to carry the outcome. Settle on a task rather than inline:
        // we're on a DOM mutation path and must not dispatch events from
        // inside it.
        log.info(.http, "image resolve", .{ .err = err, .src = src });
        const load = try frame._factory.create(ImageLoad{
            .frame = frame,
            .image = img,
            .generation = img._generation,
            .body = .empty,
        });
        errdefer frame._factory.destroy(load);
        img._complete = false;
        frame._pending_loads += 1;
        errdefer {
            frame._pending_loads -= 1;
            img._complete = true;
        }
        try frame.js.scheduler.add(load, ImageLoad.failed, 0, .{
            .name = "resource_load.image.failed",
            .finalizer = ImageLoad.finalizer,
        });
        return;
    };

    // Cache hits have the same completion semantics as network responses.
    if (frame._page.image_store.get(resolved)) |hit| {
        img.setPageBytes(frame, hit.bytes, hit.mime);
        return frame.queueLoad(Factory.protoOf(img));
    }

    const load = try frame._factory.create(ImageLoad{
        .frame = frame,
        .image = img,
        .generation = img._generation,
        .body = .empty,
    });
    errdefer frame._factory.destroy(load);

    img._complete = false;
    frame._pending_loads += 1;
    errdefer {
        frame._pending_loads -= 1;
        img._complete = true;
    }
    load.url = frame._page.frame_arena.dupe(u8, resolved) catch "";

    const transfer = try session.browser.http_client.newRequest(.{
        .ctx = load,
        .url = resolved,
        .method = .GET,
        .origin = frame.origin,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .image,
        .headers_only = false,
        .header_callback = ImageLoad.headerCallback,
        .data_callback = ImageLoad.dataCallback,
        .done_callback = ImageLoad.doneCallback,
        .error_callback = ImageLoad.errorCallback,
        .shutdown_callback = ImageLoad.shutdownCallback,
    }, &frame._http_owner);
    {
        // `deinit` fires no callbacks, so the errdefers above are still the
        // ones responsible for undoing our state on this path.
        errdefer transfer.deinit();
        // Part of mimicking the real request: origins that content-negotiate
        // (or that turn away clients which don't look like browsers) key off
        // exactly this header.
        try transfer.setHeader("Accept", "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8", .{});
        try frame.headersForRequest(transfer);
    }

    // From here the transfer owns `load`. `submit` either succeeds or has
    // already routed the failure through error_callback, which settles the
    // ImageLoad and gives the pending-load slot back.
    transfer.submit() catch |err| {
        log.warn(.http, "image fetch", .{ .err = err, .url = resolved });
    };
}

// One in-flight image fetch. Exactly one of done/error/shutdown runs, and each
// releases the `_pending_loads` slot taken above.
const ImageLoad = struct {
    frame: *Frame,
    image: *Element.Html.Image,
    generation: u32,
    status: u16 = 0,
    url: []const u8 = "",
    mime_buf: [96]u8 = undefined,
    mime_len: usize = 0,
    body: std.ArrayList(u8),

    fn headerCallback(transfer: *HttpClient.Transfer) !HttpClient.Transfer.HeaderResult {
        const self: *ImageLoad = @ptrCast(@alignCast(transfer.req.ctx));
        self.status = transfer.responseStatus() orelse 0;
        if (transfer.contentType()) |ct| {
            const n = @min(ct.len, self.mime_buf.len);
            @memcpy(self.mime_buf[0..n], ct[0..n]);
            self.mime_len = n;
        }
        return .proceed;
    }

    fn dataCallback(transfer: *HttpClient.Transfer, data: []const u8) !void {
        const self: *ImageLoad = @ptrCast(@alignCast(transfer.req.ctx));
        if (data.len == 0) return;
        try appendResource(self.frame, &self.body, data);
    }

    fn doneCallback(ctx: *anyopaque) !void {
        const self: *ImageLoad = @ptrCast(@alignCast(ctx));
        const ok = self.status >= 200 and self.status < 300;
        self.settle(if (ok) .load else .@"error");
    }

    fn errorCallback(ctx: *anyopaque, err: anyerror) void {
        const self: *ImageLoad = @ptrCast(@alignCast(ctx));
        log.info(.http, "image fetch", .{ .err = err, .status = self.status });
        self.settle(.@"error");
    }

    fn shutdownCallback(ctx: *anyopaque) void {
        const self: *ImageLoad = @ptrCast(@alignCast(ctx));
        const frame = self.frame;
        if (self.generation == self.image._generation) self.image._complete = true;
        frame._factory.destroy(self);

        // Teardown or a superseding navigation. Release the slot directly:
        // `pendingLoadCompleted` could reach `documentIsComplete`, and running
        // the load event on a frame that's being dismantled is exactly what
        // we're being told to stop doing.
        frame._pending_loads -|= 1;
    }

    // Scheduler task for a failure we knew about before making a request.
    fn failed(ctx: *anyopaque) !?u32 {
        const self: *ImageLoad = @ptrCast(@alignCast(ctx));
        self.settle(.@"error");
        return null;
    }

    // Runs instead of `failed` when the task is dropped (page teardown).
    fn finalizer(ctx: *anyopaque) void {
        shutdownCallback(ctx);
    }

    fn settle(self: *ImageLoad, kind: Frame.QueuedEvent.Kind) void {
        const frame = self.frame;
        const img = self.image;

        // A later src assignment owns the element's events now; this response
        // is only still here to give its pending-load slot back.
        const current = self.generation == img._generation;
        if (current) {
            img._complete = true;
            if (kind == .load) {
                const bytes = self.body.items;
                const mime = if (self.mime_len > 0) self.mime_buf[0..self.mime_len] else image_size.sniffMime(bytes);
                if (bytes.len > 0) {
                    img.setPageBytes(frame, bytes, mime);
                    if (self.url.len > 0) {
                        frame._page.image_store.put(frame._page.frame_arena, self.url, .{
                            .bytes = img._bytes orelse bytes,
                            .mime = img._mime,
                            .width = img._natural_w,
                            .height = img._natural_h,
                        }) catch {};
                    }
                } else if (image_size.probe(bytes)) |dim| {
                    img._natural_w = dim.width;
                    img._natural_h = dim.height;
                }
            } else {
                img.markBroken();
            }
        }

        // Released before anything below, because everything below can run JS
        // and none of it reads `self` again.
        frame._factory.destroy(self);

        if (frame.isGoingAway()) {
            frame._pending_loads -|= 1;
            return;
        }

        if (current) {
            // Queued, not dispatched: `submit` can fail synchronously, which
            // puts us inside html5ever parsing, and an event handler is free
            // to navigate. Queueing also puts these events ahead of window
            // load, which is where the spec wants them.
            frame.queueElementEvent(Factory.protoOf(img), kind) catch |err| {
                log.warn(.frame, "image queue event", .{ .err = err, .kind = kind });
            };
        }

        frame.pendingLoadCompleted();
    }
};

pub fn cache(frame: *Frame, src: []const u8) !void {
    return cacheUrl(frame, src);
}

pub fn media(frame: *Frame, el: *Element.Html.Media, src: []const u8) !void {
    const session = frame._session;
    if (frame._parse_mode == .fragment) {
        return frame.queueLoad(Factory.protoOf(el));
    }

    const arena = try session.getArena(.small, "resource_load.media");
    defer arena.release();

    const resolved = URL.resolve(arena.allocator(), frame.base(), src, .{ .encoding = frame.charset }) catch |err| {
        log.info(.http, "media resolve", .{ .err = err, .src = src });
        const load = try frame._factory.create(MediaLoad{
            .frame = frame,
            .media = el,
            .generation = el._generation,
            .body = .empty,
        });
        errdefer frame._factory.destroy(load);
        frame._pending_loads += 1;
        errdefer frame._pending_loads -= 1;
        try frame.js.scheduler.add(load, MediaLoad.failed, 0, .{
            .name = "resource_load.media.failed",
            .finalizer = MediaLoad.finalizer,
        });
        return;
    };

    if (frame._page.image_store.get(resolved)) |hit| {
        el.setBytes(frame, hit.bytes, hit.mime);
        el._ready_state = .HAVE_ENOUGH_DATA;
        el._network_state = .NETWORK_IDLE;
        return frame.queueLoad(Factory.protoOf(el));
    }

    const load = try frame._factory.create(MediaLoad{
        .frame = frame,
        .media = el,
        .generation = el._generation,
        .body = .empty,
    });
    errdefer frame._factory.destroy(load);

    frame._pending_loads += 1;
    errdefer frame._pending_loads -= 1;
    load.url = frame._page.frame_arena.dupe(u8, resolved) catch "";
    el._network_state = .NETWORK_LOADING;

    const transfer = try session.browser.http_client.newRequest(.{
        .ctx = load,
        .url = resolved,
        .method = .GET,
        .origin = frame.origin,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .fetch,
        .headers_only = false,
        .timeout_ms = 25_000,
        .header_callback = MediaLoad.headerCallback,
        .data_callback = MediaLoad.dataCallback,
        .done_callback = MediaLoad.doneCallback,
        .error_callback = MediaLoad.errorCallback,
        .shutdown_callback = MediaLoad.shutdownCallback,
    }, &frame._http_owner);
    {
        errdefer transfer.deinit();
        try transfer.setHeader("Accept", "*/*", .{});
        try transfer.setHeader("Range", "bytes=0-", .{});
        try frame.headersForRequest(transfer);
    }
    transfer.submit() catch |err| {
        log.warn(.http, "media fetch", .{ .err = err, .url = resolved });
    };
}

const MediaLoad = struct {
    frame: *Frame,
    media: *Element.Html.Media,
    generation: u32,
    status: u16 = 0,
    url: []const u8 = "",
    mime_buf: [96]u8 = undefined,
    mime_len: usize = 0,
    body: std.ArrayList(u8),

    fn headerCallback(transfer: *HttpClient.Transfer) !HttpClient.Transfer.HeaderResult {
        const self: *MediaLoad = @ptrCast(@alignCast(transfer.req.ctx));
        self.status = transfer.responseStatus() orelse 0;
        if (transfer.contentType()) |ct| {
            const n = @min(ct.len, self.mime_buf.len);
            @memcpy(self.mime_buf[0..n], ct[0..n]);
            self.mime_len = n;
        }
        return .proceed;
    }

    fn dataCallback(transfer: *HttpClient.Transfer, data: []const u8) !void {
        const self: *MediaLoad = @ptrCast(@alignCast(transfer.req.ctx));
        if (data.len == 0) return;
        try appendResource(self.frame, &self.body, data);
    }

    fn doneCallback(ctx: *anyopaque) !void {
        const self: *MediaLoad = @ptrCast(@alignCast(ctx));
        const ok = self.status >= 200 and self.status < 300;
        self.settle(if (ok) .load else .@"error");
    }

    fn errorCallback(ctx: *anyopaque, err: anyerror) void {
        const self: *MediaLoad = @ptrCast(@alignCast(ctx));
        log.info(.http, "media fetch", .{ .err = err, .status = self.status });
        self.settle(.@"error");
    }

    fn shutdownCallback(ctx: *anyopaque) void {
        const self: *MediaLoad = @ptrCast(@alignCast(ctx));
        const frame = self.frame;
        frame._factory.destroy(self);
        frame._pending_loads -|= 1;
    }

    fn failed(ctx: *anyopaque) !?u32 {
        const self: *MediaLoad = @ptrCast(@alignCast(ctx));
        self.settle(.@"error");
        return null;
    }

    fn finalizer(ctx: *anyopaque) void {
        shutdownCallback(ctx);
    }

    fn settle(self: *MediaLoad, kind: Frame.QueuedEvent.Kind) void {
        const frame = self.frame;
        const el = self.media;
        const current = self.generation == el._generation;
        if (current) {
            if (kind == .load) {
                const bytes = self.body.items;
                const mime = if (self.mime_len > 0) self.mime_buf[0..self.mime_len] else image_size.sniffMime(bytes);
                if (bytes.len > 0) {
                    el.setBytes(frame, bytes, mime);
                    el._ready_state = .HAVE_ENOUGH_DATA;
                    el._network_state = .NETWORK_IDLE;
                    if (self.url.len > 0) {
                        frame._page.image_store.put(frame._page.frame_arena, self.url, .{
                            .bytes = el._bytes orelse bytes,
                            .mime = el._mime,
                            .width = 0,
                            .height = 0,
                        }) catch {};
                    }
                }
            } else {
                el._network_state = .NETWORK_NO_SOURCE;
            }
        }

        frame._factory.destroy(self);

        if (frame.isGoingAway()) {
            frame._pending_loads -|= 1;
            return;
        }

        if (current) {
            frame.queueElementEvent(Factory.protoOf(el), kind) catch |err| {
                log.warn(.frame, "media queue event", .{ .err = err, .kind = kind });
            };
        }
        frame.pendingLoadCompleted();
    }
};

pub fn noteStyle(frame: *Frame, css: []const u8) void {
    const src = cssUrl(css) orelse return;
    cacheUrl(frame, src) catch |err| {
        log.info(.http, "background image", .{ .err = err, .src = src });
    };
}

pub fn cssUrl(css: []const u8) ?[]const u8 {
    const start = std.ascii.indexOfIgnoreCase(css, "url(") orelse return null;
    var rest = std.mem.trimStart(u8, css[start + 4 ..], " \t\n\r");
    if (rest.len == 0) return null;
    var end_ch: u8 = ')';
    if (rest[0] == '"' or rest[0] == '\'') {
        end_ch = rest[0];
        rest = rest[1..];
    }
    const end = std.mem.indexOfScalar(u8, rest, end_ch) orelse return null;
    const raw = std.mem.trim(u8, rest[0..end], " \t\n\r");
    if (raw.len == 0 or std.ascii.eqlIgnoreCase(raw, "none")) return null;
    return raw;
}

fn cacheUrl(frame: *Frame, src: []const u8) !void {
    if (frame._session.load_resources.image == false) return;
    if (frame.isGoingAway()) return;

    const arena = try frame._session.getArena(.small, "resource_load.background");
    defer arena.release();

    if (std.mem.startsWith(u8, src, "data:")) {
        if (image_size.decodeDataUrl(frame._page.frame_arena, src)) |got| {
            const dim = image_size.probe(got.bytes) orelse image_size.Size{ .width = 0, .height = 0 };
            frame._page.image_store.put(frame._page.frame_arena, src, .{
                .bytes = got.bytes,
                .mime = got.mime,
                .width = dim.width,
                .height = dim.height,
            }) catch {};
        }
        return;
    }

    const resolved = URL.resolve(arena.allocator(), frame.base(), src, .{ .encoding = frame.charset }) catch return;
    if (frame._page.image_store.contains(resolved)) return;
    try frame._page.image_store.markPending(frame._page.frame_arena, resolved);

    const load = try frame._factory.create(CacheLoad{
        .frame = frame,
        .url = try frame._page.frame_arena.dupe(u8, resolved),
        .body = .empty,
    });
    errdefer {
        frame._page.image_store.clearPending(resolved);
        frame._factory.destroy(load);
    }

    const transfer = try frame._session.browser.http_client.newRequest(.{
        .ctx = load,
        .url = resolved,
        .method = .GET,
        .origin = frame.origin,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .image,
        .headers_only = false,
        .header_callback = CacheLoad.headerCallback,
        .data_callback = CacheLoad.dataCallback,
        .done_callback = CacheLoad.doneCallback,
        .error_callback = CacheLoad.errorCallback,
        .shutdown_callback = CacheLoad.shutdownCallback,
    }, &frame._http_owner);
    {
        errdefer transfer.deinit();
        try transfer.setHeader("Accept", "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8", .{});
        try frame.headersForRequest(transfer);
    }
    transfer.submit() catch |err| {
        frame._page.image_store.clearPending(resolved);
        log.warn(.http, "background fetch", .{ .err = err, .url = resolved });
    };
}

const CacheLoad = struct {
    frame: *Frame,
    url: []const u8,
    status: u16 = 0,
    mime_buf: [96]u8 = undefined,
    mime_len: usize = 0,
    body: std.ArrayList(u8),

    fn headerCallback(transfer: *HttpClient.Transfer) !HttpClient.Transfer.HeaderResult {
        const self: *CacheLoad = @ptrCast(@alignCast(transfer.req.ctx));
        self.status = transfer.responseStatus() orelse 0;
        if (transfer.contentType()) |ct| {
            const n = @min(ct.len, self.mime_buf.len);
            @memcpy(self.mime_buf[0..n], ct[0..n]);
            self.mime_len = n;
        }
        return .proceed;
    }

    fn dataCallback(transfer: *HttpClient.Transfer, data: []const u8) !void {
        const self: *CacheLoad = @ptrCast(@alignCast(transfer.req.ctx));
        if (data.len == 0) return;
        try appendResource(self.frame, &self.body, data);
    }

    fn doneCallback(ctx: *anyopaque) !void {
        const self: *CacheLoad = @ptrCast(@alignCast(ctx));
        const frame = self.frame;
        const ok = self.status >= 200 and self.status < 300;
        if (ok and self.body.items.len > 0) {
            const bytes = self.body.items;
            const mime = if (self.mime_len > 0) self.mime_buf[0..self.mime_len] else image_size.sniffMime(bytes);
            const dim = image_size.probe(bytes) orelse image_size.Size{ .width = 0, .height = 0 };
            frame._page.image_store.put(frame._page.frame_arena, self.url, .{
                .bytes = bytes,
                .mime = frame._page.frame_arena.dupe(u8, mime) catch mime,
                .width = dim.width,
                .height = dim.height,
            }) catch {};
        } else {
            frame._page.image_store.clearPending(self.url);
        }
        frame._factory.destroy(self);
    }

    fn errorCallback(ctx: *anyopaque, err: anyerror) void {
        const self: *CacheLoad = @ptrCast(@alignCast(ctx));
        log.info(.http, "background fetch", .{ .err = err, .status = self.status });
        self.frame._page.image_store.clearPending(self.url);
        self.frame._factory.destroy(self);
    }

    fn shutdownCallback(ctx: *anyopaque) void {
        const self: *CacheLoad = @ptrCast(@alignCast(ctx));
        self.frame._page.image_store.clearPending(self.url);
        self.frame._factory.destroy(self);
    }
};

// These buffers are page-arena backed: even a cancelled request holds bytes
// until the document dies. Count chunks before allocation, not just cache hits.
fn appendResource(frame: *Frame, body: *std.ArrayList(u8), data: []const u8) !void {
    if (data.len > image_size.max_bytes - body.items.len) return error.ResponseTooLarge;
    const store = &frame._page.image_store;
    try store.reserveBytes(data.len);
    errdefer store.retained -= data.len;
    try body.appendSlice(frame._page.frame_arena, data);
}
