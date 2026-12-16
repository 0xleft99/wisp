// Copyright (C) 2023-2025  Lightpanda (Selecy SAS)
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

const js = @import("../../js/js.zig");
const URL = @import("../../URL.zig");
const HttpClient = @import("../../../network/HttpClient.zig");
const http = @import("../../../network/http.zig");

const AbortSignal = @import("../AbortSignal.zig");
const Frame = @import("../../Frame.zig");

const Request = @import("Request.zig");
const Response = @import("Response.zig");

const log = lp.log;
const Execution = js.Execution;
const Transfer = HttpClient.Transfer;

const Fetch = @This();

_exec: *const Execution,
_url: []const u8,
_buf: std.ArrayList(u8),
_response: *Response,
_resolver: js.PromiseResolver.Global,
_owns_response: bool,
_signal: ?*AbortSignal,
_head: bool,
_manual_redirect: bool,
_no_cors: bool,

pub const Input = Request.Input;
pub const InitOpts = Request.InitOpts;

pub fn init(input: Input, options: ?InitOpts, exec: *const Execution) !js.Promise {
    return start(input, options, exec, null);
}

// Window fetch and service worker dispatch must share a single Request.
// Constructing a second request can consume an upload twice on fallback.
pub fn start(input: Input, options: ?InitOpts, exec: *const Execution, frame: ?*Frame) !js.Promise {
    const resolver = exec.js.local.?.createPromiseResolver();

    // A bad RequestInit (e.g. an invalid priority) must reject the promise,
    // not throw synchronously.
    const request = Request.forFetch(input, options, exec) catch {
        resolver.rejectError("fetch init error", .{ .type_error = "Failed to construct Request" });
        return resolver.promise();
    };

    // This Request is never exposed to JS. makeRequest dupes the url/body
    // into the transfer, so nothing references it once we return.
    request.acquireRef();
    defer request.releaseRef(exec.page);

    if (request._signal) |signal| {
        if (signal._aborted) {
            resolver.reject("fetch aborted", try AbortSignal.reasonJsValue(signal._reason, exec.js.local.?));
            return resolver.promise();
        }
    }

    if (frame) |window_frame| {
        if (try @import("../ServiceWorkerContainer.zig").intercept(window_frame, request, exec)) |reply| return reply;
    }

    const response = try Response.initPending(exec);
    errdefer response.deinit(exec.page);

    const fetch = try response._arena.create(Fetch);
    fetch.* = .{
        ._exec = exec,
        ._buf = .empty,
        ._url = try response._arena.dupe(u8, request._url),
        ._resolver = try resolver.persist(),
        ._response = response,
        ._owns_response = true,
        ._signal = request._signal,
        ._head = request._method == .HEAD,
        ._manual_redirect = request._redirect == .manual,
        ._no_cors = request._mode == .@"no-cors",
    };

    if (comptime lp.IS_DEBUG) {
        log.debug(.http, "fetch", .{ .url = request._url });
    }

    const transfer = exec.newRequest(.{
        .ctx = fetch,
        .url = request._url,
        .method = request._method,
        .body = request._body,
        .resource_type = .fetch,
        .credentials_mode = switch (request._credentials) {
            .omit => .omit,
            .@"same-origin" => .same_origin,
            .include => .include,
        },
        .request_mode = switch (request._mode) {
            .cors => .cors,
            .@"no-cors" => .no_cors,
            .@"same-origin" => .same_origin,
            .navigate => @panic("fetch can't be navigate mode"),
        },
        .cache_mode = switch (request._cache) {
            .default => .default,
            .@"no-store" => .no_store,
            .reload => .reload,
            .@"no-cache" => .no_cache,
            .@"force-cache" => .force_cache,
            .@"only-if-cached" => .only_if_cached,
        },
        .origin = exec.origin(),
        .redirect = switch (request._redirect) {
            .follow => .follow,
            .manual => .manual,
            .@"error" => .@"error",
        },
        .header_callback = httpHeaderDoneCallback,
        .data_callback = httpDataCallback,
        .done_callback = httpDoneCallback,
        .error_callback = httpErrorCallback,
        .shutdown_callback = httpShutdownCallback,
    }) catch {
        response.deinit(exec.page);
        resolver.rejectError("fetch init", .{ .type_error = "Cannot create request" });
        return resolver.promise();
    };

    {
        errdefer transfer.deinit();
        // Chrome's fetch() sends `*/*` unless the caller set Accept. A
        // document Accept on a no-cors fetch is a bot signal.
        var script_accept = false;
        if (request._headers) |h| {
            script_accept = h.hasName("accept");
            try h.populateRequestHeaders(transfer);
        }
        if (!script_accept) {
            try transfer.setHeader("Accept", "*/*", .{});
        }
        try exec.headersForRequest(transfer);
        if (fetch._signal) |signal| try signal.trackTransfer(exec, transfer);
    }

    // Held for Response.deinit's abort; the error, shutdown and done
    // callbacks clear it.
    response._http_transfer = transfer;

    // Failures inside submit are dispatched to httpErrorCallback, which
    // rejects the promise and releases response._arena. Propagating the
    // error from here would also fire the `errdefer response.deinit` above
    // and double-free the arena.
    transfer.submit() catch {};
    return resolver.promise();
}

fn httpHeaderDoneCallback(transfer: *Transfer) !Transfer.HeaderResult {
    const self: *Fetch = @ptrCast(@alignCast(transfer.req.ctx));
    const is_opaque = self._no_cors and transfer.client.obey_cors and transfer._cors_cross_origin;

    if (self._signal) |signal| {
        if (signal._aborted) {
            return error.TransferCanceled;
        }
    }

    const arena = self._response._arena;
    if (!is_opaque) {
        if (transfer.getContentLength()) |cl| {
            try self._buf.ensureTotalCapacityPrecise(arena.allocator(), cl);
        }
    }

    const res = self._response;

    if (comptime lp.IS_DEBUG) {
        log.debug(.http, "request header", .{
            .source = "fetch",
            .url = self._url,
            .status = transfer.responseStatus(),
        });
    }

    res._status = transfer.responseStatus().?;
    res._status_text = std.http.Status.phrase(@enumFromInt(transfer.responseStatus().?)) orelse "";
    res._url = try arena.dupeZ(u8, transfer.req.url);
    res._is_redirected = transfer.redirectCount().? > 0;

    // no-cors mode: regardless of what the server returned, JS only ever sees
    // an opaque response — status 0, no headers, no body, url "".
    if (is_opaque) {
        res._status = 0;
        res._status_text = "";
        res._url = "";
        res._type = .@"opaque";
        res._is_redirected = false;
        return .proceed;
    }

    // redirect: "manual" surfaces the unfollowed 3xx as an opaque-redirect
    // filtered response: status 0, no headers, no body.
    if (self._manual_redirect and HttpClient.isRedirectStatus(res._status)) {
        res._status = 0;
        res._status_text = "";
        res._url = "";
        res._type = .opaqueredirect;
        res._is_redirected = false;
        return .proceed;
    }

    // The worker's URL is blob:..., which has no origin of its own. The
    // request origin is the creator's (exec.origin), same as Chrome.
    const exec = self._exec;
    const requesting_origin = exec.origin() orelse (URL.getOrigin(arena.allocator(), exec.url.*) catch null);
    const response_origin = URL.getOrigin(arena.allocator(), res._url) catch null;

    if (requesting_origin) |fo| {
        if (response_origin) |ro| {
            if (std.mem.eql(u8, fo, ro)) {
                res._type = .basic;
            } else {
                res._type = .cors;
            }
        } else {
            res._type = .basic;
        }
    } else {
        res._type = .basic;
    }

    const cors = res._type == .cors;
    const credentialed = transfer.req.credentials_mode == .include;
    var expose: ?[]const u8 = null;
    if (cors) {
        var scan = transfer.responseHeaderIterator();
        while (scan.next()) |hdr| {
            if (std.ascii.eqlIgnoreCase(hdr.name, "access-control-expose-headers")) {
                expose = try arena.dupe(u8, hdr.value);
                break;
            }
        }
    }

    var it = transfer.responseHeaderIterator();
    while (it.next()) |hdr| {
        if (cors and !corsResponseHeaderVisible(hdr.name, expose, credentialed)) continue;
        try res._headers.append(hdr.name, hdr.value, exec);
    }

    return .proceed;
}

fn corsResponseHeaderVisible(name: []const u8, expose: ?[]const u8, credentialed: bool) bool {
    // https://fetch.spec.whatwg.org/#concept-filtered-response-cors
    if (std.ascii.eqlIgnoreCase(name, "cache-control") or
        std.ascii.eqlIgnoreCase(name, "content-language") or
        std.ascii.eqlIgnoreCase(name, "content-length") or
        std.ascii.eqlIgnoreCase(name, "content-type") or
        std.ascii.eqlIgnoreCase(name, "expires") or
        std.ascii.eqlIgnoreCase(name, "last-modified") or
        std.ascii.eqlIgnoreCase(name, "pragma"))
    {
        return true;
    }
    const list = expose orelse return false;
    const trimmed = std.mem.trim(u8, list, " \t");
    if (std.mem.eql(u8, trimmed, "*")) return !credentialed;
    var parts = std.mem.splitScalar(u8, list, ',');
    while (parts.next()) |part| {
        if (std.ascii.eqlIgnoreCase(std.mem.trim(u8, part, " \t"), name)) return true;
    }
    return false;
}

fn httpDataCallback(transfer: *Transfer, data: []const u8) !void {
    const self: *Fetch = @ptrCast(@alignCast(transfer.req.ctx));

    // Check if aborted
    if (self._signal) |signal| {
        if (signal._aborted) {
            return error.TransferCanceled;
        }
    }

    if (self._no_cors and transfer.client.obey_cors and transfer._cors_cross_origin) {
        return;
    }

    try self._buf.appendSlice(self._response._arena.allocator(), data);
}

fn detach(self: *Fetch, response: *Response) void {
    if (self._signal) |signal| {
        if (response._http_transfer) |transfer| signal.untrackTransfer(transfer);
    }
    response._http_transfer = null;
}

fn httpDoneCallback(ctx: *anyopaque) !void {
    const self: *Fetch = @ptrCast(@alignCast(ctx));
    const response = self._response;
    self.detach(response);
    // Match the visible browser's network Response: HEAD and 204/205
    // expose an empty readable stream, unlike a constructed null body.
    // Opaque responses must not expose a body or response metadata.
    if (response._status != 0) {
        const empty = self._head or Response.nullBodyStatus(response._status);
        response._body = .{ .bytes = if (empty) "" else self._buf.items };
    }
    response._headers._guard = .immutable;

    http.logCompleted("fetch", self._url, response._status, self._buf.items);

    var ls: js.Local.Scope = undefined;
    self._exec.js.localScope(&ls);
    defer ls.deinit();

    const js_val = try ls.local.zigValueToJs(self._response, .{});
    self._owns_response = false;
    response._arena.report();
    return ls.toLocal(self._resolver).resolve("fetch done", js_val);
}

fn httpErrorCallback(ctx: *anyopaque, err: anyerror) void {
    const self: *Fetch = @ptrCast(@alignCast(ctx));

    log.info(.http, "request error", .{
        .source = "fetch",
        .url = self._url,
        .status = self._response._status,
        .err = err,
    });

    const response = self._response;
    self.detach(response);

    // Capture this before we reject. Rejection could trigger httpShutdownCallback
    // (via a microtask callback). But if we're here, then we'll take care of
    // cleaning up when we're done.
    const owns_response = self._owns_response;
    self._owns_response = false;

    // the response is only passed on v8 on success, if we're here, it's safe to
    // clear this. (defer since `self is in the response's arena).

    defer if (owns_response) {
        response.deinit(self._exec.page);
    };

    var ls: js.Local.Scope = undefined;
    self._exec.js.localScope(&ls);
    defer ls.deinit();

    if (self._signal) |signal| {
        if (signal._aborted) {
            ls.toLocal(self._resolver).reject("fetch aborted", signal.getReason());
            return;
        }
    }
    // fetch() must reject with a TypeError on network errors per spec
    ls.toLocal(self._resolver).rejectError("fetch error", .{ .type_error = "fetch error" });
}

fn httpShutdownCallback(ctx: *anyopaque) void {
    const self: *Fetch = @ptrCast(@alignCast(ctx));

    if (self._owns_response) {
        const response = self._response;
        self.detach(response);
        response.deinit(self._exec.page);
        // Do not access `self` after this point: the Fetch struct was
        // allocated from response._arena which has been released.
    }
}

const testing = @import("../../../testing.zig");
test "WebApi: fetch" {
    testing.expectLog(&.{ .http, .http });
    try testing.htmlRunner("net/fetch.html", .{});
    try testing.htmlRunner("net/fetch_hash_route.html", .{});
}

test "WebApi: cancel in-flight fetch" {
    try testing.htmlRunner("net/abort_transfer.html", .{});
}
