//! Origin-partitioned Cache API. Data belongs to a browser session, never a
//! script realm. Cache handles only keep an id so deletion cannot dangle.
const std = @import("std");
const js = @import("../../js/js.zig");
const URL = @import("../../URL.zig");
const Request = @import("../net/Request.zig");
const Response = @import("../net/Response.zig");
const Fetch = @import("../net/Fetch.zig");
const Execution = js.Execution;
const Promise = js.Promise;
const Allocator = std.mem.Allocator;
const heap = std.heap.c_allocator;
const CacheStorage = @This();
const Header = [2][]const u8;
const max_bytes = 16 * 1024 * 1024;
const max_caches = 64;
const max_entries = 256;

pub fn registerTypes() []const type {
    return &.{ CacheStorage, Cache };
}

pub const StoredResponse = struct {
    status: u16,
    status_text: []const u8,
    headers: []const Header,
    body: ?[]const u8,
    url: [:0]const u8,
    kind: Response.Type,

    pub fn capture(a: Allocator, res: *Response, exec: *const Execution) !StoredResponse {
        if (res.getBodyUsed()) return error.TypeError;
        const bytes: ?[]const u8 = switch (res._body) {
            .empty => null,
            .bytes => |data| try a.dupe(u8, data),
            .stream => |stream| try stream.snapshotBytes(a),
        };
        return fromBytes(a, res, bytes, exec);
    }

    fn fromBytes(a: Allocator, res: *Response, bytes: ?[]const u8, exec: *const Execution) !StoredResponse {
        _ = exec;
        const list = res._headers._list._entries.items;
        const headers = try a.alloc(Header, list.len);
        for (headers, list) |*dst, src| {
            dst.* = .{ try a.dupe(u8, src.name.str()), try a.dupe(u8, src.value.str()) };
        }
        return .{
            .url = try a.dupeZ(u8, res._url),
            .kind = res._type,
            .status = res._status,
            .status_text = try a.dupe(u8, res._status_text),
            .headers = headers,
            .body = bytes,
        };
    }

    pub fn materialize(self: StoredResponse, exec: *const Execution) !*Response {
        const response = try Response.init(null, .{ .status = self.status, .statusText = self.status_text, .headers = .{ .strings = self.headers } }, exec);
        errdefer response.deinit(exec.page);
        response._url = try response._arena.dupeZ(u8, self.url);
        response._type = self.kind;
        if (self.body) |body| response._body = .{ .bytes = try response._arena.dupe(u8, body) };
        return response;
    }
};

const Entry = struct {
    arena: std.heap.ArenaAllocator,
    key: [:0]const u8,
    response: StoredResponse,
    cost: usize,
    fn deinit(self: *Entry) void {
        self.arena.deinit();
    }
};

const Bucket = struct {
    id: u64,
    origin: []const u8,
    name: []const u8,
    entries: std.ArrayList(Entry) = .empty,

    fn deinit(self: *Bucket, store: *Store) void {
        while (self.entries.items.len != 0) self.remove(store, self.entries.items.len - 1);
        self.entries.deinit(heap);
        heap.free(self.origin);
        heap.free(self.name);
    }

    fn lookup(self: *const Bucket, key: []const u8) ?usize {
        for (self.entries.items, 0..) |entry, i| {
            if (std.mem.eql(u8, entry.key, key)) return i;
        }
        return null;
    }

    fn remove(self: *Bucket, store: *Store, index: usize) void {
        var old = self.entries.orderedRemove(index);
        store.retained -= old.cost;
        store.count -= 1;
        old.deinit();
    }
};

pub const Store = struct {
    buckets: std.ArrayList(Bucket) = .empty,
    count: usize = 0,
    retained: usize = 0,
    next: u64 = 1,

    pub fn deinit(self: *Store) void {
        for (self.buckets.items) |*bucket| bucket.deinit(self);
        self.buckets.deinit(heap);
        self.* = .{ .next = self.next };
    }

    fn find(self: *Store, origin: []const u8, name: []const u8) ?usize {
        for (self.buckets.items, 0..) |bucket, i| {
            if (std.mem.eql(u8, bucket.origin, origin) and std.mem.eql(u8, bucket.name, name)) return i;
        }
        return null;
    }

    fn ensure(self: *Store, origin: []const u8, name: []const u8) !u64 {
        if (self.find(origin, name)) |i| return self.buckets.items[i].id;
        if (self.buckets.items.len >= max_caches or name.len > 1024) return error.QuotaExceeded;
        const o = try heap.dupe(u8, origin);
        errdefer heap.free(o);
        const n = try heap.dupe(u8, name);
        errdefer heap.free(n);
        const id = self.next;
        try self.buckets.append(heap, .{ .id = id, .origin = o, .name = n });
        self.next += 1;
        return id;
    }
};

fn requestKey(input: Request.Input, exec: *const Execution) ![:0]const u8 {
    const url = switch (input) {
        .url => |v| try URL.resolve(exec.call_arena, exec.base(), v, .{ .encoding = exec.charset.* }),
        .request => |req| if (req._method == .GET) req._url else return error.TypeError,
    };
    if (!std.mem.startsWith(u8, url, "https://") and !std.mem.startsWith(u8, url, "http://")) return error.TypeError;
    const end = std.mem.indexOfScalar(u8, url, '#') orelse url.len;
    if (end > 8192) return error.TypeError;
    return exec.call_arena.dupeZ(u8, url[0..end]);
}

fn fail(exec: *const Execution) Promise {
    return exec.js.local.?.rejectPromise(.{ .type_error = "Invalid cache operation" });
}

pub const Cache = struct {
    id: u64 = 0,

    fn bucket(self: *Cache, exec: *const Execution) ?*Bucket {
        const origin = exec.origin() orelse return null;
        for (exec.session.cache_storage.buckets.items) |*item| {
            if (item.id == self.id and std.mem.eql(u8, item.origin, origin)) return item;
        }
        return null;
    }

    pub fn match(self: *Cache, input: Request.Input, exec: *const Execution) !Promise {
        const local = exec.js.local.?;
        const item = self.bucket(exec) orelse return fail(exec);
        const key = requestKey(input, exec) catch return local.resolvePromise(js.Undefined{});
        const i = item.lookup(key) orelse return local.resolvePromise(js.Undefined{});
        return local.resolvePromise(try item.entries.items[i].response.materialize(exec));
    }

    pub fn delete(self: *Cache, input: Request.Input, exec: *const Execution) !Promise {
        const item = self.bucket(exec) orelse return fail(exec);
        const key = requestKey(input, exec) catch return exec.js.local.?.resolvePromise(false);
        const i = item.lookup(key) orelse return exec.js.local.?.resolvePromise(false);
        item.remove(&exec.session.cache_storage, i);
        return exec.js.local.?.resolvePromise(true);
    }

    fn save(self: *Cache, key: [:0]const u8, res: *Response, exec: *const Execution) !void {
        const item = self.bucket(exec) orelse return error.TypeError;
        const store = &exec.session.cache_storage;
        if (res._status == 206 or res._type == .@"error" or res._type == .@"opaque" or res._type == .opaqueredirect) return error.TypeError;
        // Never serve a response selected for a different request header.
        if (res._headers.hasName("vary")) return error.NotSupported;
        var mem = std.heap.ArenaAllocator.init(heap);
        errdefer mem.deinit();
        const a = mem.allocator();
        const saved = try StoredResponse.capture(a, res, exec);
        const url = try a.dupeZ(u8, key);
        const cost = mem.queryCapacity();
        const old = item.lookup(key);
        const replaced = if (old) |i| item.entries.items[i].cost else 0;
        if (cost > max_bytes - (store.retained - replaced) or (old == null and store.count >= max_entries)) return error.QuotaExceeded;
        try item.entries.ensureUnusedCapacity(heap, 1);
        if (old) |i| item.remove(store, i);
        item.entries.appendAssumeCapacity(.{ .arena = mem, .response = saved, .key = url, .cost = cost });
        store.retained += cost;
        store.count += 1;
        // Commit consumption only after the entry and quota checks succeeded.
        if (res._body == .stream) res._body.stream.finishBody();
        res._body_used = res._body != .empty;
    }

    pub fn put(self: *Cache, input: Request.Input, res: *Response, exec: *const Execution) !Promise {
        const key = requestKey(input, exec) catch return fail(exec);
        self.save(key, res, exec) catch return fail(exec);
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }

    const Add = struct {
        exec: *const Execution,
        cache: *Cache,
        key: [:0]const u8,
        resolver: js.PromiseResolver.Global,
        fn failed(self: *Add) void {
            self.exec.js.local.?.toLocal(self.resolver).rejectError("cache.add", .{ .type_error = "Resource was not cacheable" });
        }
        fn fetched(self: *Add, response: *Response) void {
            if (!response.isOK()) return self.failed();
            self.cache.save(self.key, response, self.exec) catch return self.failed();
            self.exec.js.local.?.toLocal(self.resolver).resolve("cache.add", js.Undefined{});
        }
    };

    pub fn add(self: *Cache, input: Request.Input, exec: *const Execution) !Promise {
        const key = requestKey(input, exec) catch return fail(exec);
        const local = exec.js.local.?;
        const resolver = local.createPromiseResolver();
        const state = try exec.arena.create(Add);
        state.* = .{ .exec = exec, .cache = self, .key = try exec.arena.dupeZ(u8, key), .resolver = try resolver.persist() };
        const pending = try Fetch.init(input, null, exec);
        _ = try pending.thenAndCatch(local.newCallback(Add.fetched, state), local.newCallback(Add.failed, state));
        return resolver.promise();
    }

    pub fn keys(self: *Cache, exec: *const Execution) !Promise {
        const item = self.bucket(exec) orelse return fail(exec);
        const result = try exec.call_arena.alloc(*Request, item.entries.items.len);
        for (result, item.entries.items) |*dst, entry| dst.* = try Request.init(.{ .url = entry.key }, null, exec);
        return exec.js.local.?.resolvePromise(result);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Cache);
        pub const Meta = struct {
            pub const name = "Cache";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const match = bridge.function(Cache.match, .{});
        pub const put = bridge.function(Cache.put, .{});
        pub const add = bridge.function(Cache.add, .{});
        pub const delete = bridge.function(Cache.delete, .{});
        pub const keys = bridge.function(Cache.keys, .{});
    };
};

_anchor: bool = false,

pub fn open(_: *CacheStorage, name: []const u8, exec: *const Execution) !Promise {
    const origin = exec.origin() orelse return fail(exec);
    const id = exec.session.cache_storage.ensure(origin, name) catch return fail(exec);
    return exec.js.local.?.resolvePromise(try exec._factory.create(Cache{ .id = id }));
}
pub fn has(_: *CacheStorage, name: []const u8, exec: *const Execution) !Promise {
    const origin = exec.origin() orelse return fail(exec);
    return exec.js.local.?.resolvePromise(exec.session.cache_storage.find(origin, name) != null);
}
pub fn delete(_: *CacheStorage, name: []const u8, exec: *const Execution) !Promise {
    const origin = exec.origin() orelse return fail(exec);
    const store = &exec.session.cache_storage;
    const i = store.find(origin, name) orelse return exec.js.local.?.resolvePromise(false);
    var old = store.buckets.orderedRemove(i);
    old.deinit(store);
    return exec.js.local.?.resolvePromise(true);
}
pub fn keys(_: *CacheStorage, exec: *const Execution) !Promise {
    const origin = exec.origin() orelse return fail(exec);
    var result: std.ArrayList([]const u8) = .empty;
    for (exec.session.cache_storage.buckets.items) |bucket| {
        if (std.mem.eql(u8, origin, bucket.origin)) try result.append(exec.call_arena, bucket.name);
    }
    return exec.js.local.?.resolvePromise(result.items);
}
pub fn match(_: *CacheStorage, input: Request.Input, exec: *const Execution) !Promise {
    const origin = exec.origin() orelse return fail(exec);
    const key = requestKey(input, exec) catch return exec.js.local.?.resolvePromise(js.Undefined{});
    for (exec.session.cache_storage.buckets.items) |item| {
        if (!std.mem.eql(u8, origin, item.origin)) continue;
        const i = item.lookup(key) orelse continue;
        return exec.js.local.?.resolvePromise(try item.entries.items[i].response.materialize(exec));
    }
    return exec.js.local.?.resolvePromise(js.Undefined{});
}
pub const JsApi = struct {
    pub const bridge = js.Bridge(CacheStorage);
    pub const Meta = struct {
        pub const name = "CacheStorage";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };
    pub const open = bridge.function(CacheStorage.open, .{});
    pub const match = bridge.function(CacheStorage.match, .{});
    pub const has = bridge.function(CacheStorage.has, .{});
    pub const keys = bridge.function(CacheStorage.keys, .{});
    pub const delete = bridge.function(CacheStorage.delete, .{});
};

const testing = @import("../../../testing.zig");
test "WebApi: origin cache storage" {
    try testing.htmlRunner("net/cache_storage.html", .{});
}
