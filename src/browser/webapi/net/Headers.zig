const std = @import("std");
const lp = @import("lightpanda");

const js = @import("../../js/js.zig");
const Mime = @import("../../Mime.zig");

const KeyValueList = @import("../KeyValueList.zig");

const log = lp.log;
const Execution = js.Execution;

const Headers = @This();

_list: KeyValueList,
_guard: Guard = .none,
_view: ?*KeyValueList = null,

// What mutation JS can make
pub const Guard = enum {
    none, // don't block anything
    response, // block forbidden response headers
    immutable, // block everythig
};

pub const InitOpts = union(enum) {
    obj: *Headers,
    strings: []const [2][]const u8,
    js_obj: js.Object,
};

pub fn init(opts_: ?InitOpts, exec: *const Execution) !*Headers {
    return initGuarded(opts_, .none, exec);
}

pub fn initGuarded(opts_: ?InitOpts, guard: Guard, exec: *const Execution) !*Headers {
    var list = blk: {
        const opts = opts_ orelse break :blk KeyValueList.init();
        switch (opts) {
            .obj => |obj| break :blk try KeyValueList.copy(exec.arena, obj._list),
            .js_obj => |js_obj| {
                var list = try KeyValueList.fromJsObject(exec.arena, js_obj, normalizeHeaderName, exec.buf);
                try validateAndNormalize(&list);
                break :blk list;
            },
            .strings => |kvs| {
                var list = try KeyValueList.fromArray(exec.arena, kvs, normalizeHeaderName, exec.buf);
                try validateAndNormalize(&list);
                break :blk list;
            },
        }
    };

    if (guard == .response) {
        // easier to use the KVL's creation upfront and then strip these out
        list.delete("set-cookie", null);
        list.delete("set-cookie2", null);
    }

    return exec._factory.create(Headers{
        ._list = list,
        ._guard = guard,
    });
}

pub fn isForbiddenResponseHeaderName(name: []const u8) bool {
    if (std.ascii.eqlIgnoreCase(name, "set-cookie")) {
        return true;
    }

    if (std.ascii.eqlIgnoreCase(name, "set-cookie2")) {
        // yup, this is a real, never used / deprecated, header
        return true;
    }

    return false;
}

const Mutation = enum { proceed, ignore };

fn checkGuard(self: *const Headers, name: []const u8) !Mutation {
    return switch (self._guard) {
        .none => .proceed,
        .immutable => error.TypeError,
        .response => if (isForbiddenResponseHeaderName(name)) .ignore else .proceed,
    };
}

pub fn append(self: *Headers, name: []const u8, value: []const u8, exec: *const Execution) !void {
    if (!Mime.isHttpToken(name)) return error.TypeError;
    const normalized_name = normalizeHeaderName(name, exec.buf);
    const trimmed = std.mem.trim(u8, value, &Mime.HTTP_WHITESPACE);
    if (!Mime.isHttpHeaderValue(trimmed)) return error.TypeError;
    const mutation = try self.checkGuard(normalized_name);
    if (mutation == .ignore) {
        return;
    }
    try self._list.append(exec.arena, normalized_name, trimmed);
    try self.refreshView(exec);
}

pub fn delete(self: *Headers, name: []const u8, exec: *const Execution) !void {
    if (!Mime.isHttpToken(name)) return error.TypeError;
    const normalized_name = normalizeHeaderName(name, exec.buf);
    const mutation = try self.checkGuard(normalized_name);
    if (mutation == .ignore) {
        return;
    }
    self._list.delete(normalized_name, null);
    try self.refreshView(exec);
}

pub fn get(self: *const Headers, name: []const u8, exec: *const Execution) !?[]const u8 {
    if (!Mime.isHttpToken(name)) return error.TypeError;
    const normalized_name = normalizeHeaderName(name, exec.buf);
    const all_values = try self._list.getAll(exec.local_arena, normalized_name);

    if (all_values.len == 0) {
        return null;
    }
    if (all_values.len == 1) {
        return all_values[0];
    }
    return try std.mem.join(exec.local_arena, ", ", all_values);
}

pub fn getSetCookie(self: *const Headers, exec: *const Execution) ![]const []const u8 {
    return self._list.getAll(exec.local_arena, "set-cookie");
}

fn jsHas(self: *const Headers, name: []const u8, exec: *const Execution) !bool {
    if (!Mime.isHttpToken(name)) return error.TypeError;
    return self.has(name, exec);
}

pub fn has(self: *const Headers, name: []const u8, exec: *const Execution) bool {
    const normalized_name = normalizeHeaderName(name, exec.buf);
    return self._list.has(normalized_name, null);
}

pub fn set(self: *Headers, name: []const u8, value: []const u8, exec: *const Execution) !void {
    if (!Mime.isHttpToken(name)) return error.TypeError;
    const normalized_name = normalizeHeaderName(name, exec.buf);
    const trimmed = std.mem.trim(u8, value, &Mime.HTTP_WHITESPACE);
    if (!Mime.isHttpHeaderValue(trimmed)) return error.TypeError;
    const mutation = try self.checkGuard(normalized_name);
    if (mutation == .ignore) {
        return;
    }
    try self._list.set(exec.arena, normalized_name, trimmed);
    try self.refreshView(exec);
}

// The network and getSetCookie need the individual field lines. Build
// a separate sorted and combined JS view only if iteration is requested.
// Keep its address stable so an iterator observes later mutations.
fn iterationView(self: *Headers, exec: *const Execution) !*KeyValueList {
    if (self._view) |view| return view;
    const view = try exec.arena.create(KeyValueList);
    view.* = .{};
    self._view = view;
    errdefer self._view = null;
    try self.refreshView(exec);
    return view;
}

fn refreshView(self: *Headers, exec: *const Execution) !void {
    const view = self._view orelse return;
    view._entries.clearRetainingCapacity();
    try view._entries.appendSlice(exec.arena, self._list._entries.items);
    const items = view._entries.items;
    // Stable sort: values of one field must keep insertion order.
    std.mem.sort(KeyValueList.Entry, items, {}, struct {
        fn less(_: void, a: KeyValueList.Entry, b: KeyValueList.Entry) bool {
            return std.mem.lessThan(u8, a.name.str(), b.name.str());
        }
    }.less);
    var start: usize = 0;
    var out: usize = 0;
    while (start < items.len) : (out += 1) {
        const first = &items[start];
        var end = start + 1;
        if (!first.name.eqlSlice("set-cookie")) {
            while (end < items.len and items[end].name.eql(first.name)) end += 1;
        }
        items[out] = first.*;
        if (end > start + 1) {
            var joined: std.Io.Writer.Allocating = .init(exec.call_arena);
            for (items[start..end], 0..) |*entry, index| {
                if (index != 0) try joined.writer.writeAll(", ");
                try joined.writer.writeAll(entry.value.str());
            }
            items[out].value = try lp.String.init(exec.arena, joined.written(), .{});
        }
        start = end;
    }
    view._entries.items.len = out;
}

pub fn keys(self: *Headers, exec: *const js.Execution) !*KeyValueList.KeyIterator {
    return KeyValueList.KeyIterator.init(.{ .list = self, .kv = try self.iterationView(exec) }, exec);
}

pub fn values(self: *Headers, exec: *const js.Execution) !*KeyValueList.ValueIterator {
    return KeyValueList.ValueIterator.init(.{ .list = self, .kv = try self.iterationView(exec) }, exec);
}

pub fn entries(self: *Headers, exec: *const js.Execution) !*KeyValueList.EntryIterator {
    return KeyValueList.EntryIterator.init(.{ .list = self, .kv = try self.iterationView(exec) }, exec);
}

pub fn forEach(self: *Headers, cb_: js.Function, js_this_: ?js.Object, exec: *const Execution) !void {
    const cb = if (js_this_) |js_this| try cb_.withThis(js_this) else cb_;

    const view = try self.iterationView(exec);
    var index: usize = 0;
    while (index < view._entries.items.len) : (index += 1) {
        const entry = &view._entries.items[index];
        var caught: js.TryCatch.Caught = .{};
        cb.tryCall(void, .{ entry.value.str(), entry.name.str(), self }, &caught) catch {
            log.debug(.js, "forEach callback", .{ .caught = caught, .source = "headers" });
        };
    }
}

const HttpClient = @import("../../../network/HttpClient.zig");
pub fn hasName(self: *const Headers, name: []const u8) bool {
    for (self._list._entries.items) |entry| {
        if (std.ascii.eqlIgnoreCase(entry.name.str(), name)) return true;
    }
    return false;
}

pub fn populateRequestHeaders(self: *Headers, transfer: *HttpClient.Transfer) !void {
    for (self._list._entries.items) |entry| {
        try transfer.appendHeader(entry.name.str(), entry.value.str(), .{ .source = .author });
    }
}

fn normalizeHeaderName(name: []const u8, buf: []u8) []const u8 {
    if (name.len > buf.len) {
        return name;
    }
    return std.ascii.lowerString(buf, name);
}

/// Validate names and normalize/validate values for a script-provided header
/// init, trimming values in place. The trim is allocation-free (see
/// `String.trim`), so an untrimmed value keeps its original storage.
fn validateAndNormalize(list: *KeyValueList) !void {
    for (list._entries.items) |*entry| {
        // A valid header name is exactly a non-empty HTTP token.
        if (Mime.isHttpToken(entry.name.str()) == false) {
            return error.TypeError;
        }
        // A valid header value is a byte string without NUL, LF or CR.
        const trimmed = entry.value.trim(&Mime.HTTP_WHITESPACE);
        if (Mime.isHttpHeaderValue(trimmed.str()) == false) {
            return error.TypeError;
        }
        entry.value = trimmed;
    }
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Headers);

    pub const Meta = struct {
        pub const name = "Headers";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(Headers.init, .{});
    pub const append = bridge.function(Headers.append, .{});
    pub const delete = bridge.function(Headers.delete, .{});
    pub const get = bridge.function(Headers.get, .{});
    pub const getSetCookie = bridge.function(Headers.getSetCookie, .{});
    pub const has = bridge.function(Headers.jsHas, .{});
    pub const set = bridge.function(Headers.set, .{});
    pub const keys = bridge.function(Headers.keys, .{});
    pub const values = bridge.function(Headers.values, .{});
    pub const entries = bridge.function(Headers.entries, .{});
    // Fetch Headers are iterable; Object.fromEntries and spread use this.
    pub const symbol_iterator = bridge.iterator(Headers.entries, .{});
    pub const forEach = bridge.function(Headers.forEach, .{});
};

const testing = @import("../../../testing.zig");
test "WebApi: Headers" {
    try testing.htmlRunner("net/headers.html", .{});
}
