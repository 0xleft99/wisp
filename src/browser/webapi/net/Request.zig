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
const http = @import("../../../network/http.zig");

const URL = @import("../URL.zig");
const Page = @import("../../Page.zig");
const Blob = @import("../Blob.zig");
const AbortSignal = @import("../AbortSignal.zig");
const ContentTypeIterator = @import("../../Mime.zig").ContentTypeIterator;

const Headers = @import("Headers.zig");
const FormData = @import("FormData.zig");
const body_init = @import("body_init.zig");
const BodyInit = body_init.BodyInit;
const ReadableStream = @import("../streams/ReadableStream.zig");
const StreamConsumer = @import("Response.zig").StreamConsumer;

const Execution = js.Execution;

const Request = @This();

_rc: lp.RC = .{},
_url: [:0]const u8,
_method: http.Method,
_headers: ?*Headers,
_body: ?[]const u8,
_arena: *lp.Arena,
_cache: Cache,
_credentials: Credentials,
_redirect: Redirect,
_mode: Mode,
_signal: ?*AbortSignal,
_body_used: bool = false,
// Byte-backed bodies materialize a stream only when script reads .body.
// A caller-supplied stream has no byte buffer until the transport needs it.
_stream: ?*ReadableStream = null,

pub const Input = union(enum) {
    request: *Request,
    url: [:0]const u8,
};

pub const InitOpts = struct {
    body: ?BodyInit = null,
    cache: ?Cache = null,
    credentials: ?Credentials = null,
    duplex: ?[]const u8 = null,
    headers: ?Headers.InitOpts = null,
    method: ?[]const u8 = null,
    mode: ?Mode = null,
    priority: ?[]const u8 = null,
    redirect: ?Redirect = null,
    signal: ?*AbortSignal = null,
};

const Priority = enum { high, low, auto };

const Redirect = enum {
    follow,
    manual,
    @"error",
    pub const js_enum_from_string = true;
};

const Credentials = enum {
    omit,
    include,
    @"same-origin",
    pub const js_enum_from_string = true;
};

const Cache = enum {
    default,
    @"no-store",
    reload,
    @"no-cache",
    @"force-cache",
    @"only-if-cached",
    pub const js_enum_from_string = true;
};

const Mode = enum {
    cors,
    @"no-cors",
    @"same-origin",
    navigate,
    pub const js_enum_from_string = true;
};

pub fn init(input: Input, opts_: ?InitOpts, exec: *const Execution) !*Request {
    return construct(input, opts_, exec, .construct);
}

pub fn forFetch(input: Input, opts: ?InitOpts, exec: *const Execution) !*Request {
    return construct(input, opts, exec, .transport);
}

const Purpose = enum { construct, clone, transport };

fn construct(input: Input, opts_: ?InitOpts, exec: *const Execution, comptime purpose: Purpose) !*Request {
    const source = if (input == .request) input.request else null;
    const arena = try exec.getPinnedArena(.medium, "Request");
    errdefer arena.release();

    const url = switch (input) {
        .url => |u| try URL.resolve(arena.allocator(), exec.base(), u, .{ .encoding = exec.charset.* }),
        .request => |r| try arena.dupeZ(u8, r._url),
    };

    const opts = opts_ orelse InitOpts{};
    if (opts.priority) |p| {
        if (std.meta.stringToEnum(Priority, p) == null) {
            return error.InvalidArgument;
        }
    }

    const method = if (opts.method) |m|
        try parseMethod(m, exec)
    else switch (input) {
        .url => .GET,
        .request => |r| r._method,
    };

    const mode = opts.mode orelse if (source) |r| r._mode else Mode.cors;
    const cache = opts.cache orelse if (source) |r| r._cache else Cache.default;
    if (mode == .navigate or (cache == .@"only-if-cached" and mode != .@"same-origin")) return error.TypeError;
    if (mode == .@"no-cors" and method != .GET and method != .HEAD and method != .POST) return error.TypeError;
    if (opts.duplex) |duplex| if (!std.mem.eql(u8, duplex, "half")) return error.TypeError;

    const inherit_body = opts.body == null and source != null and source.?.hasBody();
    if ((opts.body != null or inherit_body) and (method == .GET or method == .HEAD)) return error.TypeError;
    if (inherit_body and source.?.unusable()) return error.TypeError;

    var headers: ?*Headers = null;
    if (opts.headers) |h| {
        headers = try Headers.init(h, exec);
    } else if (source) |r| {
        if (r._headers) |h| headers = try Headers.init(.{ .obj = h }, exec);
    }

    var body: ?[]const u8 = null;
    var stream: ?*ReadableStream = null;
    if (opts.body) |b| {
        if (b == .stream) {
            if (opts.duplex == null or mode == .@"no-cors" or b.stream.getLocked() or b.stream._disturbed) return error.TypeError;
            stream = b.stream;
        } else {
            const extracted = try b.extract(arena.allocator());
            body = extracted.bytes;
            if (extracted.content_type) |ct| {
                const hs = headers orelse try Headers.init(null, exec);
                if (!hs.has("content-type", exec)) try hs.append("content-type", ct, exec);
                headers = hs;
            }
        }
    } else if (inherit_body) {
        const r = source.?;
        if (r._body) |data| {
            body = try arena.dupe(u8, data);
        } else {
            if (mode == .@"no-cors") return error.TypeError;
            stream = r._stream;
        }
    }

    const input_signal = opts.signal orelse if (source) |r| r._signal else null;
    // A transport-only request never escapes to JS. Subscribe directly
    // rather than retaining an extra dependent for every fetch.
    const signal = if (purpose != .transport and input_signal != null)
        try AbortSignal.dependent(&.{input_signal.?}, exec)
    else
        input_signal;

    const self = try arena.create(Request);
    self.* = .{
        ._url = url,
        ._arena = arena,
        ._method = method,
        ._headers = headers,
        ._cache = cache,
        ._credentials = opts.credentials orelse if (source) |r| r._credentials else .@"same-origin",
        ._redirect = opts.redirect orelse if (source) |r| r._redirect else .follow,
        ._mode = mode,
        ._body = body,
        ._signal = signal,
    };
    // Do not disturb the source until validation and construction succeed.
    if (stream) |upstream| {
        if (purpose == .transport) {
            // HTTP uploads are still buffered. Reject a pending source rather
            // than silently sending an empty or partial body.
            self._body = try upstream.collectBodyBytes(arena.allocator());
        } else if (inherit_body) {
            const branches = try upstream.fork(exec, true);
            self._stream = branches[1];
            if (purpose == .clone) {
                source.?._stream = branches[0];
            } else {
                _ = try branches[0].cancel(null, exec);
            }
        } else {
            self._stream = upstream;
        }
    }
    if (inherit_body) {
        const r = source.?;
        if (r._body != null) {
            if (r._stream) |view| view.finishBody();
            // Both copies still have their own immutable bytes. The original
            // stream is locked by cloning, but its new branch is unused.
            if (purpose == .clone) r._stream = null;
        }
        if (purpose != .clone) r._body_used = true;
    }
    arena.report();
    return self;
}

pub fn deinit(self: *Request, _: *Page) void {
    self._arena.release();
}

pub fn releaseRef(self: *Request, page: *Page) void {
    self._rc.release(self, page);
}

pub fn acquireRef(self: *Request) void {
    self._rc.acquire();
}

fn parseMethod(method: []const u8, exec: *const Execution) !http.Method {
    if (method.len > "propfind".len) {
        return error.InvalidMethod;
    }

    const lower = std.ascii.lowerString(exec.buf, method);

    const method_lookup = std.StaticStringMap(http.Method).initComptime(.{
        .{ "get", .GET },
        .{ "post", .POST },
        .{ "delete", .DELETE },
        .{ "put", .PUT },
        .{ "patch", .PATCH },
        .{ "head", .HEAD },
        .{ "options", .OPTIONS },
        .{ "propfind", .PROPFIND },
    });
    return method_lookup.get(lower) orelse return error.InvalidMethod;
}

pub fn getUrl(self: *const Request) []const u8 {
    return self._url;
}

pub fn getMethod(self: *const Request) []const u8 {
    return @tagName(self._method);
}

pub fn getCache(self: *const Request) []const u8 {
    return @tagName(self._cache);
}

pub fn getCredentials(self: *const Request) []const u8 {
    return @tagName(self._credentials);
}

pub fn getRedirect(self: *const Request) []const u8 {
    return @tagName(self._redirect);
}

pub fn getMode(self: *const Request) []const u8 {
    return @tagName(self._mode);
}

pub fn getSignal(self: *Request, exec: *const Execution) !*AbortSignal {
    if (self._signal) |signal| return signal;
    const signal = try AbortSignal.init(exec);
    self._signal = signal;
    return signal;
}

pub fn getDuplex(_: *const Request) []const u8 {
    return "half";
}

pub fn getBody(self: *Request, exec: *const Execution) !?*ReadableStream {
    if (self._stream) |stream| return stream;
    const data = self._body orelse return null;
    self._stream = try ReadableStream.fromBody(data, self._body_used, exec);
    return self._stream;
}

pub fn getHeaders(self: *Request, exec: *const Execution) !*Headers {
    if (self._headers) |headers| {
        return headers;
    }

    const headers = try Headers.init(null, exec);
    self._headers = headers;
    return headers;
}

fn hasBody(self: *const Request) bool {
    return self._body != null or self._stream != null;
}

pub fn getBodyUsed(self: *const Request) bool {
    return self._body_used or (self._stream != null and self._stream.?._disturbed);
}

fn unusable(self: *const Request) bool {
    return self.getBodyUsed() or (self._stream != null and self._stream.?.getLocked());
}

fn consume(self: *Request, exec: *const Execution, mode: StreamConsumer.Mode) !?js.Promise {
    if (!self.hasBody()) return null;
    if (self.unusable()) return exec.js.local.?.rejectPromise(.{ .type_error = "Request body is locked or consumed" });
    if (self._stream) |stream| {
        if (self._body == null) {
            const mime = if (self._headers) |h| try h.get("content-type", exec) orelse "" else "";
            return try StreamConsumer.start(stream, exec, mode, mime);
        }
        stream.finishBody();
    }
    self._body_used = true;
    return null;
}

pub fn blob(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .blob)) |rejected| {
        return rejected;
    }

    const body = self._body orelse "";
    const headers = try self.getHeaders(exec);
    const content_type = try headers.get("content-type", exec) orelse "";

    const b = try Blob.initFromBytes(body, content_type, exec);
    return local.resolvePromise(b);
}

pub fn text(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .text)) |rejected| {
        return rejected;
    }
    return local.resolvePromise(body_init.stripUtf8Bom(self._body orelse ""));
}

pub fn json(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .json)) |rejected| {
        return rejected;
    }

    const value = local.parseJSON(body_init.stripUtf8Bom(self._body orelse "")) catch {
        return local.rejectPromise(.{ .syntax_error = "failed to parse" });
    };
    return local.resolvePromise(try value.persist());
}

pub fn arrayBuffer(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .array_buffer)) |rejected| {
        return rejected;
    }
    return local.resolvePromise(js.ArrayBuffer{ .values = self._body orelse "" });
}

pub fn bytes(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .bytes)) |rejected| {
        return rejected;
    }
    return local.resolvePromise(js.TypedArray(u8){ .values = self._body orelse "" });
}

pub fn formData(self: *Request, exec: *const Execution) !js.Promise {
    const local = exec.js.local.?;
    if (try self.consume(exec, .form)) |rejected| {
        return rejected;
    }

    // Per Fetch, a null body acts as an empty byte sequence.
    const body = self._body orelse "";

    const headers = try self.getHeaders(exec);
    const content_type = try headers.get("content-type", exec) orelse {
        return local.rejectPromise(.{ .type_error = "Failed to parse body as FormData" });
    };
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

pub fn clone(self: *Request, exec: *const Execution) !*Request {
    return construct(.{ .request = self }, null, exec, .clone);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Request);

    pub const Meta = struct {
        pub const name = "Request";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(Request.init, .{});
    pub const url = bridge.accessor(Request.getUrl, null, .{});
    pub const method = bridge.accessor(Request.getMethod, null, .{});
    pub const headers = bridge.accessor(Request.getHeaders, null, .{});
    pub const cache = bridge.accessor(Request.getCache, null, .{});
    pub const credentials = bridge.accessor(Request.getCredentials, null, .{});
    pub const redirect = bridge.accessor(Request.getRedirect, null, .{});
    pub const mode = bridge.accessor(Request.getMode, null, .{});
    pub const signal = bridge.accessor(Request.getSignal, null, .{});
    pub const body = bridge.accessor(Request.getBody, null, .{});
    pub const duplex = bridge.accessor(Request.getDuplex, null, .{});
    pub const bodyUsed = bridge.accessor(Request.getBodyUsed, null, .{});
    pub const blob = bridge.function(Request.blob, .{});
    pub const text = bridge.function(Request.text, .{});
    pub const json = bridge.function(Request.json, .{});
    pub const arrayBuffer = bridge.function(Request.arrayBuffer, .{});
    pub const bytes = bridge.function(Request.bytes, .{});
    pub const formData = bridge.function(Request.formData, .{});
    pub const clone = bridge.function(Request.clone, .{});
};

const testing = @import("../../../testing.zig");
test "WebApi: Request" {
    try testing.htmlRunner("net/request.html", .{});
}

test "Fetch: browser request and response comparison" {
    try compareFetch("fetch_lifecycle");
    try compareFetch("fetch_edges");
    try compareFetch("fetch_transport");
}

// Values recorded in a visible reference browser on the identical local
// fixtures. No external API, credentials or browser installation in CI.
fn compareFetch(comptime name: []const u8) !void {
    const page = try testing.pageTest("fixtures/" ++ name ++ ".html", .{});
    defer page.close();
    var runner = page.session.runner(.{});
    try runner.waitForScript(page.frame_id, "document.title==='ready'", 3000);
    const frame = page.frame().?;
    var scope: js.Local.Scope = undefined;
    frame.js.localScope(&scope);
    defer scope.deinit();
    const out = try scope.local.exec("document.querySelector('#out').textContent", null);
    const expected: []const u8 = @embedFile("../../tests/fixtures/" ++ name ++ ".json");
    try testing.expectJson(expected, try out.toStringSlice());
}
