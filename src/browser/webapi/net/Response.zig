// Copyright (C) 2023-2026 Lightpanda (Selecy SAS)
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
const Page = @import("../../Page.zig");
const Transfer = @import("../../../network/HttpClient.zig").Transfer;

const Blob = @import("../Blob.zig");
const ReadableStream = @import("../streams/ReadableStream.zig");
const FormData = @import("FormData.zig");

const Headers = @import("Headers.zig");
const body_init = @import("body_init.zig");

const ContentTypeIterator = @import("../../Mime.zig").ContentTypeIterator;

const Execution = js.Execution;
const Allocator = std.mem.Allocator;

const Response = @This();

pub const Type = enum {
    basic,
    cors,
    default,
    @"error",
    @"opaque",
    opaqueredirect,
};

_rc: lp.RC = .{},
_status: u16,
_arena: *lp.Arena,
_headers: *Headers,
_body: Body = .empty,
_type: Type,
_status_text: []const u8,
_url: [:0]const u8,
_is_redirected: bool,
_http_transfer: ?*Transfer = null,
_body_used: bool = false,
_consumed_stream: ?*ReadableStream = null,

const Body = union(enum) {
    empty,
    bytes: []const u8,
    stream: *ReadableStream,
};

const InitOpts = struct {
    headers: ?Headers.InitOpts = null,
    status: u16 = 200,
    statusText: ?[]const u8 = null,
};

pub const BodyInit = body_init.BodyInit;

fn validateInit(opts_: ?InitOpts, has_body: bool) !void {
    const opts = opts_ orelse return;
    if (opts.status < 200 or opts.status > 599) return error.RangeError;
    if (has_body and nullBodyStatus(opts.status)) return error.TypeError;
    if (opts.statusText) |text| {
        for (text) |c| if ((c < 0x20 and c != '\t') or c == 0x7f) return error.TypeError;
    }
}

pub fn nullBodyStatus(status: u16) bool {
    return switch (status) {
        101, 103, 204, 205, 304 => true,
        else => false,
    };
}

pub fn init(body_: ?BodyInit, opts_: ?InitOpts, exec: *const Execution) !*Response {
    try validateInit(opts_, body_ != null);
    if (body_) |body| {
        if (body == .stream and (body.stream.getLocked() or body.stream._disturbed)) return error.TypeError;
    }
    const session = exec.session;

    const bucket: lp.ArenaPool.BucketSize = blk: {
        const body = body_ orelse break :blk .small;
        if (body == .stream) {
            // A stream body is referenced below, never copied into the arena.
            break :blk .small;
        }
        const hint = body.sizeHint() orelse break :blk .large;
        break :blk session.arena_pool.bucketFor(hint + 512);
    };

    const arena = try session.getPinnedArena(bucket, "Response");
    errdefer arena.release();
    return initWithArena(arena, body_, opts_, exec);
}

// fetch()'s response shell.
pub fn initPending(exec: *const Execution) !*Response {
    const arena = try exec.session.getPinnedArena(.large, "Response.pending");
    errdefer arena.release();
    return initWithArena(arena, null, .{ .status = 0 }, exec);
}

fn initWithArena(arena: *lp.Arena, body_: ?BodyInit, opts_: ?InitOpts, exec: *const Execution) !*Response {
    const opts = opts_ orelse InitOpts{};
    const status_text = if (opts.statusText) |st| try arena.dupe(u8, st) else "";

    var content_type: ?[]const u8 = null;
    const body: Body = blk: {
        const b = body_ orelse break :blk .empty;
        switch (b) {
            .stream => |stream| break :blk .{ .stream = stream },
            else => {
                const extracted = try b.extract(arena.allocator());
                content_type = extracted.content_type;
                break :blk .{ .bytes = extracted.bytes };
            },
        }
    };

    const headers = try Headers.initGuarded(opts.headers, .response, exec);
    if (content_type) |ct| {
        if (!headers.has("content-type", exec)) {
            try headers.append("content-type", ct, exec);
        }
    }

    const self = try arena.create(Response);
    self.* = .{
        ._arena = arena,
        ._status = opts.status,
        ._status_text = status_text,
        ._url = "",
        ._body = body,
        ._type = .default,
        ._is_redirected = false,
        ._headers = headers,
    };
    arena.report();
    return self;
}

pub fn createError(exec: *const Execution) !*Response {
    const session = exec.session;
    const arena = try session.getPinnedArena(.tiny, "Response.error");
    errdefer arena.release();

    const self = try arena.create(Response);
    self.* = .{
        ._arena = arena,
        ._status = 0,
        ._status_text = "",
        ._url = "",
        ._body = .empty,
        ._type = .@"error",
        ._is_redirected = false,
        ._headers = try .initGuarded(null, .immutable, exec),
    };
    arena.report();
    return self;
}

pub fn createRedirect(url_: []const u8, status_: ?u16, exec: *const Execution) !*Response {
    const status = status_ orelse 302;
    switch (status) {
        301, 302, 303, 307, 308 => {},
        else => return error.RangeError,
    }

    const session = exec.session;
    const arena = try session.getPinnedArena(.small, "Response.redirect");
    errdefer arena.release();

    const location = try URL.resolve(arena.allocator(), exec.base(), url_, .{ .encoding = exec.charset.* });

    const headers = try Headers.init(null, exec);
    // append location directly, then lock the headers
    try headers.set("location", location, exec);
    headers._guard = .immutable;

    const self = try arena.create(Response);
    self.* = .{
        ._arena = arena,
        ._status = status,
        ._status_text = "",
        ._url = "",
        ._body = .empty,
        ._type = .default,
        ._is_redirected = false,
        ._headers = headers,
    };
    arena.report();
    return self;
}

pub fn createJson(data: js.Value, opts_: ?InitOpts, exec: *const Execution) !*Response {
    try validateInit(opts_, true);
    const session = exec.session;
    const arena = try session.getPinnedArena(.medium, "Response.json");
    errdefer arena.release();

    const json = data.toJson(arena.allocator()) catch |err| switch (err) {
        error.JsException => return error.TryCatchRethrow,
        else => return err,
    };
    if (std.mem.eql(u8, json, "undefined")) {
        return error.TypeError;
    }

    const opts = opts_ orelse InitOpts{};
    const status_text = if (opts.statusText) |st| try arena.dupe(u8, st) else "";

    const headers = try Headers.initGuarded(opts.headers, .response, exec);
    if (!headers.has("content-type", exec)) {
        try headers.append("content-type", "application/json", exec);
    }

    const self = try arena.create(Response);
    self.* = .{
        ._arena = arena,
        ._status = opts.status,
        ._status_text = status_text,
        ._url = "",
        ._body = .{ .bytes = json },
        ._type = .default,
        ._is_redirected = false,
        ._headers = headers,
    };
    arena.report();
    return self;
}

pub fn deinit(self: *Response, _: *Page) void {
    if (self._http_transfer) |resp| {
        resp.cancel();
        self._http_transfer = null;
    }
    self._arena.release();
}

pub fn releaseRef(self: *Response, page: *Page) void {
    self._rc.release(self, page);
}

pub fn acquireRef(self: *Response) void {
    self._rc.acquire();
}

pub fn getStatus(self: *const Response) u16 {
    return self._status;
}

pub fn getStatusText(self: *const Response) []const u8 {
    return self._status_text;
}

pub fn getURL(self: *const Response) []const u8 {
    return self._url;
}

pub fn isRedirected(self: *const Response) bool {
    return self._is_redirected;
}

pub fn getHeaders(self: *const Response) *Headers {
    return self._headers;
}

pub fn getType(self: *const Response) []const u8 {
    return @tagName(self._type);
}

pub fn getBody(self: *Response, exec: *const Execution) !?*ReadableStream {
    if (self._consumed_stream) |stream| return stream;
    return switch (self._body) {
        .empty => null,
        .stream => |stream| stream,
        .bytes => |body| {
            const stream = try ReadableStream.fromBody(body, self._body_used, exec);
            self._body = .{ .stream = stream };
            return stream;
        },
    };
}

pub fn isOK(self: *const Response) bool {
    return self._status >= 200 and self._status <= 299;
}

pub fn getBodyUsed(self: *const Response) bool {
    return switch (self._body) {
        .empty => false,
        .stream => |stream| self._body_used or stream._disturbed,
        .bytes => self._body_used,
    };
}

// Marks a present body consumed; returns a rejected promise if it already was.
fn consume(self: *Response, local: *const js.Local) ?js.Promise {
    switch (self._body) {
        .empty => return null,
        else => {},
    }
    if (self.getBodyUsed()) {
        return local.rejectPromise(.{ .type_error = "Body has already been read" });
    }
    if (self._body == .stream) {
        const stream = self._body.stream;
        if (stream.getLocked()) return local.rejectPromise(.{ .type_error = "Body is locked" });
        if (stream._state == .closed) {
            const data = stream.collectBodyBytes(self._arena.allocator()) catch
                return local.rejectPromise(.{ .type_error = "Cannot read stream body" });
            self._consumed_stream = stream;
            self._body = .{ .bytes = data };
        }
    }
    self._body_used = true;
    return null;
}

pub fn getText(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| {
        return rejected;
    }

    const body = switch (self._body) {
        .bytes => |b| body_init.stripUtf8Bom(b),
        .empty => "",
        .stream => |stream| return StreamConsumer.start(stream, exec, .text, try self._headers.get("content-type", exec) orelse ""),
    };
    return local.resolvePromise(body);
}

pub fn getJson(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| {
        return rejected;
    }

    const body = switch (self._body) {
        .bytes => |b| body_init.stripUtf8Bom(b),
        .empty => "",
        .stream => |stream| return StreamConsumer.start(stream, exec, .json, try self._headers.get("content-type", exec) orelse ""),
    };
    const value = local.parseJSON(body) catch {
        return local.rejectPromise(.{ .syntax_error = "failed to parse" });
    };
    return local.resolvePromise(try value.persist());
}

pub fn arrayBuffer(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| {
        return rejected;
    }

    return switch (self._body) {
        .bytes => |body| local.resolvePromise(js.ArrayBuffer{ .values = body }),
        .empty => local.resolvePromise(js.ArrayBuffer{ .values = "" }),
        .stream => |stream| StreamConsumer.start(stream, exec, .array_buffer, ""),
    };
}

/// Async consumer for reading all data from a ReadableStream
pub const StreamConsumer = struct {
    const ReadableStreamDefaultReader = @import("../streams/ReadableStreamDefaultReader.zig");

    execution: *const Execution,
    total_len: usize,
    arena: Allocator,
    reader: *ReadableStreamDefaultReader,
    chunks: std.ArrayList([]const u8),
    resolver: js.PromiseResolver.Global,

    mode: Mode,
    mime: []const u8,

    pub const Mode = enum { array_buffer, text, json, bytes, blob, form };

    pub fn start(stream: *ReadableStream, exec: *const Execution, mode: Mode, mime: []const u8) !js.Promise {
        const local = exec.js.local.?;
        var resolver = local.createPromiseResolver();
        const promise = resolver.promise();

        const reader = try stream.getReader(exec);

        const state = try exec.arena.create(StreamConsumer);
        state.* = .{
            .execution = exec,
            .reader = reader,
            .mode = mode,
            .mime = try exec.arena.dupe(u8, mime),
            .chunks = .empty,
            .total_len = 0,
            .arena = exec.arena,
            .resolver = try resolver.persist(),
        };

        try state.pumpRead();
        return promise;
    }

    fn pumpRead(self: *StreamConsumer) !void {
        const local = self.execution.js.local.?;
        const read_promise = try self.reader.read(self.execution);

        const then_fn = local.newCallback(onReadFulfilled, self);
        const catch_fn = local.newCallback(onReadRejected, self);

        _ = read_promise.thenAndCatch(then_fn, catch_fn) catch {
            self.finish(local, null);
        };
    }

    const ReadData = struct {
        done: bool,
        value: js.Value,
    };

    fn onReadFulfilled(self: *StreamConsumer, data_: ?ReadData) void {
        const local = self.execution.js.local.?;

        const data = data_ orelse {
            return self.finish(local, null);
        };

        self._onReadFulfilled(data) catch {
            self.finish(local, null);
        };
    }

    fn _onReadFulfilled(self: *StreamConsumer, data: ReadData) !void {
        const exec = self.execution;
        const local = exec.js.local.?;

        if (data.done) {
            // Stream is finished, concatenate all chunks and resolve
            // Fetch consumes the stream permanently; retain its read lock.
            const result = try self.concatenateChunks(exec.call_arena);
            const resolver = local.toLocal(self.resolver);
            switch (self.mode) {
                .array_buffer => resolver.resolve("arrayBuffer complete", js.ArrayBuffer{ .values = result }),
                .bytes => resolver.resolve("bytes complete", js.TypedArray(u8){ .values = result }),
                .text => resolver.resolve("text complete", body_init.stripUtf8Bom(result)),
                .json => {
                    const parsed = local.parseJSON(body_init.stripUtf8Bom(result)) catch {
                        resolver.rejectError("json parse", .{ .syntax_error = "failed to parse" });
                        return;
                    };
                    resolver.resolve("json complete", parsed);
                },
                .blob => resolver.resolve("blob complete", try Blob.initFromBytes(result, self.mime, exec)),
                .form => resolver.resolve("form complete", try parseFormBody(result, self.mime, exec)),
            }
            return;
        }

        const value = data.value;
        if (!value.isTypedArray() and !value.isArrayBufferView() and !value.isArrayBuffer() and value.isString() == null) return error.TypeError;
        const bytes_in = try value.toStringSmart();
        if (bytes_in.len > 32 * 1024 * 1024 - self.total_len) return error.ResponseTooLarge;
        try self.chunks.append(self.arena, try self.arena.dupe(u8, bytes_in));
        self.total_len += bytes_in.len;
        try self.pumpRead();
    }

    fn onReadRejected(self: *StreamConsumer) void {
        self.finish(self.execution.js.local.?, null);
    }

    fn concatenateChunks(self: *StreamConsumer, allocator: Allocator) ![]const u8 {
        if (self.chunks.items.len == 0) {
            return "";
        }
        if (self.chunks.items.len == 1) {
            return self.chunks.items[0];
        }
        return std.mem.join(allocator, "", self.chunks.items);
    }

    fn finish(self: *StreamConsumer, local: *const js.Local, err: ?[]const u8) void {
        local.toLocal(self.resolver).rejectError("arrayBuffer error", .{ .type_error = err orelse "Failed to read stream" });
    }
};

pub fn blob(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| return rejected;
    const body = switch (self._body) {
        .bytes => |b| b,
        .empty => "",
        .stream => |stream| return StreamConsumer.start(stream, exec, .blob, try self._headers.get("content-type", exec) orelse ""),
    };
    const content_type = try self._headers.get("content-type", exec) orelse "";
    const b = try Blob.initFromBytes(body, content_type, exec);
    return local.resolvePromise(b);
}

pub fn bytes(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| return rejected;
    const body = switch (self._body) {
        .bytes => |b| b,
        .empty => "",
        .stream => |stream| return StreamConsumer.start(stream, exec, .bytes, try self._headers.get("content-type", exec) orelse ""),
    };
    return local.resolvePromise(js.TypedArray(u8){ .values = body });
}

pub fn formData(self: *Response, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (self.consume(local)) |rejected| return rejected;
    const body = switch (self._body) {
        .bytes => |b| b,
        .empty => "",
        .stream => |stream| return StreamConsumer.start(stream, exec, .form, try self._headers.get("content-type", exec) orelse ""),
    };

    const content_type = try self._headers.get("content-type", exec) orelse {
        return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" });
    };
    return parseFormBody(body, content_type, exec);
}

fn parseFormBody(body: []const u8, content_type: []const u8, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    var it = ContentTypeIterator.init(content_type);
    const essence = it.essence;

    // [RFC7578]
    // Parse bytes, using the value of the `boundary` parameter from mimeType,
    // per the rules set forth in Returning Values from Forms: multipart/form-data.
    if (std.ascii.eqlIgnoreCase(essence, "multipart/form-data")) {
        const boundary = it.findBoundary();
        if (boundary.len == 0) {
            return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" });
        }

        const form_data = FormData.initFromMultipart(body, boundary, exec) catch |err| switch (err) {
            error.OutOfMemory => return err,
            else => return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" }),
        };
        return local.resolvePromise(form_data);
    }

    if (std.ascii.eqlIgnoreCase(essence, "application/x-www-form-urlencoded")) {
        const form_data = FormData.initFromUrlEncoded(body, exec) catch |err| switch (err) {
            error.OutOfMemory => return err,
            else => return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" }),
        };
        return local.resolvePromise(form_data);
    }

    return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" });
}

pub fn clone(self: *Response, exec: *const Execution) !*Response {
    const session = exec.session;
    if (self.getBodyUsed()) return error.TypeError;
    const body_len = switch (self._body) {
        .bytes => |b| b.len,
        .empty => 0,
        .stream => 0,
    };
    const arena = try session.getPinnedArena(body_len + self._url.len + 256, "Response.clone");
    errdefer arena.release();

    const body: Body = switch (self._body) {
        .bytes => |b| .{ .bytes = try arena.dupe(u8, b) },
        .empty => .empty,
        .stream => |stream| blk: {
            if (stream.getLocked()) return error.TypeError;
            const branches = try stream.fork(exec, true);
            self._body = .{ .stream = branches[0] };
            break :blk .{ .stream = branches[1] };
        },
    };
    const status_text = try arena.dupe(u8, self._status_text);
    const url = try arena.dupeZ(u8, self._url);

    const cloned = try arena.create(Response);
    cloned.* = .{
        ._arena = arena,
        ._status = self._status,
        ._status_text = status_text,
        ._url = url,
        ._body = body,
        ._type = self._type,
        ._is_redirected = self._is_redirected,
        ._headers = try .initGuarded(.{ .obj = self._headers }, self._headers._guard, exec),
        ._http_transfer = null,
    };
    arena.report();
    return cloned;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Response);

    pub const Meta = struct {
        pub const name = "Response";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(Response.init, .{});

    pub const @"error" = bridge.function(Response.createError, .{ .static = true });
    pub const redirect = bridge.function(Response.createRedirect, .{ .static = true });
    // Response.json (staticc) conflicts with resposne.json, hence the `js_name` option
    pub const json_static = bridge.function(Response.createJson, .{ .static = true, .js_name = "json" });

    pub const ok = bridge.accessor(Response.isOK, null, .{});
    pub const status = bridge.accessor(Response.getStatus, null, .{});
    pub const statusText = bridge.accessor(Response.getStatusText, null, .{});
    pub const @"type" = bridge.accessor(Response.getType, null, .{});
    pub const text = bridge.function(Response.getText, .{});
    pub const json = bridge.function(Response.getJson, .{});
    pub const headers = bridge.accessor(Response.getHeaders, null, .{});
    pub const body = bridge.accessor(Response.getBody, null, .{});
    pub const bodyUsed = bridge.accessor(Response.getBodyUsed, null, .{});
    pub const url = bridge.accessor(Response.getURL, null, .{});
    pub const redirected = bridge.accessor(Response.isRedirected, null, .{});
    pub const arrayBuffer = bridge.function(Response.arrayBuffer, .{});
    pub const blob = bridge.function(Response.blob, .{});
    pub const bytes = bridge.function(Response.bytes, .{});
    pub const formData = bridge.function(Response.formData, .{});
    pub const clone = bridge.function(Response.clone, .{});
};

const testing = @import("../../../testing.zig");
test "WebApi: Response" {
    try testing.htmlRunner("net/response.html", .{});
}

test "WebApi: async stream tee" {
    try testing.htmlRunner("net/stream_fork.html", .{});
}
