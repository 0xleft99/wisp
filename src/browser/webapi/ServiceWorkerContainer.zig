//! Session-scoped Service Worker registrations. Only immutable script data
//! crosses documents. A live worker belongs to a frame, never to a process.
const std = @import("std");
const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const Event = @import("Event.zig");
const WorkerGlobalScope = @import("WorkerGlobalScope.zig");
const URL = @import("../URL.zig");
const Fetch = @import("net/Fetch.zig");
const Request = @import("net/Request.zig");
const Response = @import("net/Response.zig");
const StoredResponse = @import("storage/CacheStorage.zig").StoredResponse;
const Execution = js.Execution;
const Promise = js.Promise;
const Container = @This();
const heap = std.heap.c_allocator;

pub fn registerTypes() []const type {
    return &.{ Container, Registration, Worker };
}

const Script = struct {
    id: u64,
    scope: [:0]const u8,
    url: [:0]const u8,
    source: []const u8,
    fn deinit(self: Script) void {
        heap.free(self.scope);
        heap.free(self.url);
        heap.free(self.source);
    }
};

pub const Registry = struct {
    scripts: std.ArrayList(Script) = .empty,
    next: u64 = 1,

    pub fn deinit(self: *Registry) void {
        for (self.scripts.items) |script| script.deinit();
        self.scripts.deinit(heap);
        self.* = .{ .next = self.next };
    }

    fn forget(self: *Registry, id: u64) bool {
        for (self.scripts.items, 0..) |script, i| {
            if (script.id == id) {
                self.scripts.orderedRemove(i).deinit();
                return true;
            }
        }
        return false;
    }

    fn find(self: *const Registry, url: []const u8) ?Script {
        var best: ?Script = null;
        for (self.scripts.items) |item| {
            if (std.mem.startsWith(u8, url, item.scope) and (best == null or item.scope.len > best.?.scope.len)) best = item;
        }
        return best;
    }

    fn commit(self: *Registry, reg: *Registration) !u64 {
        var previous: ?u64 = null;
        for (self.scripts.items) |s| {
            if (std.mem.eql(u8, s.scope, reg.scope)) previous = s.id;
        }
        if (self.scripts.items.len >= 8 and previous == null) return error.QuotaExceeded;
        const scope = try heap.dupeZ(u8, reg.scope);
        errdefer heap.free(scope);
        const url = try heap.dupeZ(u8, reg.script);
        errdefer heap.free(url);
        const source = try heap.dupe(u8, reg.source);
        errdefer heap.free(source);
        const id = self.next;
        try self.scripts.append(heap, .{ .scope = scope, .url = url, .source = source, .id = id });
        self.next += 1;
        if (previous) |old| _ = self.forget(old);
        return id;
    }
};

frame: *Frame,
registrations: std.ArrayList(*Registration) = .empty,
controller: ?*Worker = null,
ready: ?js.PromiseResolver.Global = null,
ready_settled: bool = false,

pub fn forFrame(frame: *Frame) !?*Container {
    if (!frame._session.load_resources.worker or frame.origin == null or !URL.isPotentiallyTrustworthy(frame.origin.?)) return null;
    if (frame._service_container) |existing| return existing;
    const result = try frame._factory.create(Container{ .frame = frame });
    frame._service_container = result;
    if (frame._session.services.find(frame.url)) |script| {
        const reg = try result.restoreScript(script);
        result.controller = &reg.worker;
    }
    return result;
}

pub fn deinit(self: *Container) void {
    for (self.registrations.items) |reg| {
        if (reg.worker.global) |global| global._proto.deinit();
    }
    self.registrations = .empty;
    self.controller = null;
}

fn restoreScript(self: *Container, script: Script) !*Registration {
    for (self.registrations.items) |reg| {
        if (reg.id == script.id) return reg;
    }
    const reg = try self.make(script.scope, script.url);
    reg.id = script.id;
    reg.source = try self.frame.arena.dupe(u8, script.source);
    try reg.start();
    reg.worker.state = .activated;
    return reg;
}

fn make(self: *Container, scope: [:0]const u8, url: [:0]const u8) !*Registration {
    if (self.registrations.items.len >= 16) return error.QuotaExceeded;
    const frame = self.frame;
    const reg = try frame._factory.create(Registration{
        .owner = self,
        .scope = try frame.arena.dupeZ(u8, scope),
        .script = try frame.arena.dupeZ(u8, url),
        .worker = undefined,
    });
    reg.worker = .{ .registration = reg };
    try self.registrations.append(frame.arena, reg);
    return reg;
}

pub fn getController(self: *Container) ?*Worker {
    return self.controller;
}

fn notifyReady(self: *Container, reg: *Registration) void {
    if (self.ready_settled or self.ready == null or !std.mem.startsWith(u8, self.frame.url, reg.scope)) return;
    self.ready_settled = true;
    var ls: js.Local.Scope = undefined;
    self.frame.js.localScope(&ls);
    defer ls.deinit();
    ls.toLocal(self.ready.?).resolve("service ready", reg);
}

pub fn getReady(self: *Container, exec: *const Execution) !Promise {
    const local = exec.js.local.?;
    if (self.ready == null) self.ready = try local.createPromiseResolver().persist();
    if (self.frame._session.services.find(self.frame.url)) |s| self.notifyReady(try self.restoreScript(s));
    return local.toLocal(self.ready.?).promise();
}

const Options = struct { scope: ?[]const u8 = null, type: []const u8 = "classic" };

fn reject(exec: *const Execution) Promise {
    return exec.js.local.?.rejectPromise(.{ .type_error = "Service worker request failed" });
}

fn valid(url: [:0]const u8, exec: *const Execution) bool {
    if (!exec.isSameOrigin(url) or !URL.isPotentiallyTrustworthy(url)) return false;
    if (!std.mem.startsWith(u8, url, "http://") and !std.mem.startsWith(u8, url, "https://")) return false;
    if (std.mem.indexOfAny(u8, url, "#@") != null) return false;
    return std.ascii.indexOfIgnoreCase(url, "%2f") == null and std.ascii.indexOfIgnoreCase(url, "%5c") == null;
}

pub fn register(self: *Container, src: []const u8, opts_: ?Options, exec: *const Execution) anyerror!Promise {
    const opts = opts_ orelse Options{};
    if (!std.mem.eql(u8, opts.type, "classic") or !exec.session.load_resources.worker) return reject(exec);
    const script = URL.resolve(exec.call_arena, exec.base(), src, .{}) catch return reject(exec);
    if (!valid(script, exec)) return reject(exec);
    const dir = try URL.resolve(exec.call_arena, script, ".", .{});
    const scope = if (opts.scope) |v| URL.resolve(exec.call_arena, exec.base(), v, .{}) catch return reject(exec) else dir;
    if (!valid(scope, exec) or !std.mem.startsWith(u8, scope, dir)) return reject(exec);
    for (self.registrations.items) |old| {
        if (old.worker.state != .redundant and std.mem.eql(u8, old.scope, scope) and std.mem.eql(u8, old.script, script)) {
            if (old.completion) |promise| return exec.js.local.?.toLocal(promise).promise();
            return exec.js.local.?.resolvePromise(old);
        }
    }
    return self.install(scope, script, exec);
}

fn install(self: *Container, scope: [:0]const u8, url: [:0]const u8, exec: *const Execution) anyerror!Promise {
    const reg = self.make(scope, url) catch return reject(exec);
    const local = exec.js.local.?;
    const resolver = local.createPromiseResolver();
    reg.completion = try resolver.persist();
    const fetch = try Fetch.init(.{ .url = reg.script }, .{ .mode = .@"same-origin", .redirect = .@"error" }, exec);
    _ = try fetch.thenAndCatch(local.newCallback(Registration.fetched, reg), local.newCallback(Registration.failure, reg));
    return resolver.promise();
}

pub fn getRegistration(self: *Container, url_: ?[]const u8, exec: *const Execution) !Promise {
    const url = if (url_) |v| try URL.resolve(exec.call_arena, exec.base(), v, .{}) else self.frame.url;
    if (!exec.isSameOrigin(url)) return reject(exec);
    const script = exec.session.services.find(url) orelse return exec.js.local.?.resolvePromise(js.Undefined{});
    return exec.js.local.?.resolvePromise(try self.restoreScript(script));
}

pub fn getRegistrations(self: *Container, exec: *const Execution) !Promise {
    var regs: std.ArrayList(*Registration) = .empty;
    for (exec.session.services.scripts.items) |script| {
        if (exec.isSameOrigin(script.scope)) try regs.append(exec.call_arena, try self.restoreScript(script));
    }
    return exec.js.local.?.resolvePromise(regs.items);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Container);
    pub const Meta = struct {
        pub const name = "ServiceWorkerContainer";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };
    pub const controller = bridge.accessor(Container.getController, null, .{});
    pub const ready = bridge.accessor(Container.getReady, null, .{});
    pub const register = bridge.function(Container.register, .{});
    pub const getRegistration = bridge.function(Container.getRegistration, .{});
    pub const getRegistrations = bridge.function(Container.getRegistrations, .{});
};

pub const Worker = struct {
    registration: *Registration,
    state: enum { installing, installed, activating, activated, redundant } = .installing,
    global: ?*Global = null,
    pub fn getState(self: *Worker) []const u8 {
        return @tagName(self.state);
    }
    pub fn getScriptURL(self: *Worker) []const u8 {
        return self.registration.script;
    }
    pub const JsApi = struct {
        pub const bridge = js.Bridge(Worker);
        pub const Meta = struct {
            pub const name = "ServiceWorker";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const state = bridge.accessor(Worker.getState, null, .{});
        pub const scriptURL = bridge.accessor(Worker.getScriptURL, null, .{});
    };
};

pub const Registration = struct {
    // Keep the embedded worker distinct from the registration's address.
    anchor: u8 align(16) = 0,
    owner: *Container,
    scope: [:0]const u8,
    script: [:0]const u8,
    source: []const u8 = "",
    id: u64 = 0,
    worker: Worker,
    completion: ?js.PromiseResolver.Global = null,
    claiming: bool = false,

    fn start(self: *Registration) !void {
        const frame = self.owner.frame;
        const session = frame._session;
        const global = try WorkerGlobalScope.init(frame.arena, self.script, .service, Global{ ._proto = undefined, .registration = self }, false, session.nextFrameId(), session.nextLoaderId(), frame);
        self.worker.global = global;
        var ls: js.Local.Scope = undefined;
        global._proto.js.localScope(&ls);
        defer ls.deinit();
        var caught: js.TryCatch = undefined;
        caught.init(&ls.local);
        defer caught.deinit();
        try ls.local.eval(self.source, self.script);
    }

    fn failure(self: *Registration) void {
        self.worker.state = .redundant;
        const pending = self.completion orelse return;
        self.completion = null;
        var ls: js.Local.Scope = undefined;
        self.owner.frame.js.localScope(&ls);
        defer ls.deinit();
        ls.toLocal(pending).rejectError("service install", .{ .type_error = "Service worker install failed" });
    }

    fn fetched(self: *Registration, res: *Response) void {
        self.evaluate(res) catch self.failure();
    }

    fn evaluate(self: *Registration, res: *Response) !void {
        const frame = self.owner.frame;
        if (!res.isOK() or res._is_redirected or !frame.isSameOrigin(res._url)) return error.SecurityError;
        const raw = try res._headers.get("content-type", &frame.js.execution) orelse return error.TypeError;
        var parts = std.mem.splitScalar(u8, raw, ';');
        const mime = std.mem.trim(u8, parts.first(), &std.ascii.whitespace);
        if (!std.ascii.eqlIgnoreCase(mime, "text/javascript") and !std.ascii.eqlIgnoreCase(mime, "application/javascript")) return error.TypeError;
        const code = switch (res._body) {
            .bytes => |b| b,
            else => return error.TypeError,
        };
        if (code.len > 1024 * 1024) return error.QuotaExceeded;
        self.source = try frame.arena.dupe(u8, code);
        try self.start();
        try self.lifecycle("install");
    }

    fn lifecycle(self: *Registration, comptime name: []const u8) anyerror!void {
        const w = self.worker.global.?._proto;
        var ls: js.Local.Scope = undefined;
        w.js.localScope(&ls);
        defer ls.deinit();
        const state = try w.arena.create(Lifetime);
        state.* = .{ .reg = self };
        const event = try Event.initTrusted(comptime .wrap(name), .{}, w._page);
        const obj = (try ls.local.zigValueToJs(event, .{})).toObject();
        _ = try obj.set("waitUntil", ls.local.newCallback(Lifetime.waitUntil, state), .{});
        try w.dispatch(w.asEventTarget(), event, null, .{ .run_microtasks = false });
        state.finished();
    }

    fn advance(self: *Registration) anyerror!void {
        switch (self.worker.state) {
            .installing => {
                self.worker.state = .installed;
                self.worker.state = .activating;
                try self.lifecycle("activate");
            },
            .activating => {
                const frame = self.owner.frame;
                self.id = try frame._session.services.commit(self);
                self.worker.state = .activated;
                for (self.owner.registrations.items) |other| {
                    if (other != self and std.mem.eql(u8, other.scope, self.scope) and other.worker.state == .activated) other.worker.state = .redundant;
                }
                if (self.claiming and std.mem.startsWith(u8, frame.url, self.scope)) self.owner.controller = &self.worker;
                self.owner.notifyReady(self);
                const resolver = self.completion orelse return;
                self.completion = null;
                var ls: js.Local.Scope = undefined;
                frame.js.localScope(&ls);
                defer ls.deinit();
                ls.toLocal(resolver).resolve("service activated", self);
            },
            else => {},
        }
    }

    pub fn getScope(self: *Registration) []const u8 {
        return self.scope;
    }
    pub fn getActive(self: *Registration) ?*Worker {
        return if (self.worker.state == .activated or self.worker.state == .activating) &self.worker else null;
    }
    pub fn getInstalling(self: *Registration) ?*Worker {
        return if (self.worker.state == .installing) &self.worker else null;
    }
    pub fn getWaiting(self: *Registration) ?*Worker {
        return if (self.worker.state == .installed) &self.worker else null;
    }
    pub fn unregister(self: *Registration, exec: *const Execution) !Promise {
        const removed = exec.session.services.forget(self.id);
        if (removed) {
            self.worker.state = .redundant;
            if (self.owner.controller == &self.worker) self.owner.controller = null;
        }
        return exec.js.local.?.resolvePromise(removed);
    }
    pub fn update(self: *Registration, exec: *const Execution) !Promise {
        if (self.worker.state != .activated) return reject(exec);
        return self.owner.install(self.scope, self.script, exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Registration);
        pub const Meta = struct {
            pub const name = "ServiceWorkerRegistration";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const active = bridge.accessor(Registration.getActive, null, .{});
        pub const installing = bridge.accessor(Registration.getInstalling, null, .{});
        pub const waiting = bridge.accessor(Registration.getWaiting, null, .{});
        pub const scope = bridge.accessor(Registration.getScope, null, .{});
        pub const unregister = bridge.function(Registration.unregister, .{});
        pub const update = bridge.function(Registration.update, .{});
    };
};

const Lifetime = struct {
    reg: *Registration,
    pending: usize = 1,
    failed: bool = false,

    fn waitUntil(self: *Lifetime, value: js.Value) !void {
        if (self.pending == 0 or !value.isPromise()) return error.InvalidState;
        self.pending += 1;
        errdefer self.pending -= 1;
        _ = try value.toPromise().thenAndCatch(value.local.newCallback(finished, self), value.local.newCallback(rejected, self));
    }
    fn rejected(self: *Lifetime) void {
        self.failed = true;
        self.finished();
    }
    fn finished(self: *Lifetime) void {
        if (self.pending == 0) return;
        self.pending -= 1;
        if (self.pending != 0) return;
        if (self.failed) return self.reg.failure();
        self.reg.advance() catch self.reg.failure();
    }
};

pub const Global = struct {
    pub const Proto = WorkerGlobalScope;
    _proto: *WorkerGlobalScope,
    registration: *Registration,
    pub fn getRegistration(self: *Global) *Registration {
        return self.registration;
    }
    pub fn getClients(self: *Global, exec: *const Execution) !js.Object {
        const obj = exec.js.local.?.newObject();
        _ = try obj.set("claim", exec.js.local.?.newCallback(claim, self), .{});
        return obj;
    }
    fn claim(self: *Global) !Promise {
        const reg = self.registration;
        const exec = &self._proto.js.execution;
        if (reg.worker.state != .activating and reg.worker.state != .activated) return reject(exec);
        reg.claiming = true;
        if (reg.worker.state == .activated and std.mem.startsWith(u8, reg.owner.frame.url, reg.scope)) reg.owner.controller = &reg.worker;
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub fn skipWaiting(_: *Global, exec: *const Execution) !Promise {
        // There is no background process or second live version in Core.
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub const JsApi = struct {
        pub const bridge = js.Bridge(Global);
        pub const Meta = struct {
            pub const name = "ServiceWorkerGlobalScope";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const registration = bridge.accessor(Global.getRegistration, null, .{});
        pub const clients = bridge.accessor(Global.getClients, null, .{});
        pub const skipWaiting = bridge.function(Global.skipWaiting, .{});
    };
};

// The service realm is separate from the page. Only response data crosses
// the boundary, never a JS object or a pointer into a worker-owned arena.
const Reply = struct {
    page: *const Execution,
    worker: *const Execution,
    resolver: js.PromiseResolver.Global,
    signal: ?*@import("AbortSignal.zig"),
    accepting: bool = true,
    called: bool = false,
    done: bool = false,

    fn respondWith(self: *Reply, value: js.Value) !void {
        if (self.called or !self.accepting) return error.InvalidState;
        const local = value.local;
        const promise = if (value.isPromise()) value.toPromise() else try local.resolvePromise(value);
        _ = try promise.thenAndCatch(local.newCallback(answer, self), local.newCallback(fail, self));
        self.called = true;
    }

    fn answer(self: *Reply, value: js.Value) void {
        if (self.done) return;
        const res = value.local.jsValueToZig(*Response, value) catch return self.fail();
        if (res._type == .@"error" or res._type == .@"opaque" or res._type == .opaqueredirect) return self.fail();
        if (self.signal) |signal| if (signal._aborted) return self.fail();
        var arena = std.heap.ArenaAllocator.init(heap);
        defer arena.deinit();
        const saved = StoredResponse.capture(arena.allocator(), res, self.worker) catch return self.fail();
        var ls: js.Local.Scope = undefined;
        self.page.js.localScope(&ls);
        defer ls.deinit();
        const response = saved.materialize(self.page) catch return self.fail();
        self.done = true;
        ls.toLocal(self.resolver).resolve("worker fetch", response);
    }
    fn fail(self: *Reply) void {
        if (self.done) return;
        self.done = true;
        var ls: js.Local.Scope = undefined;
        self.page.js.localScope(&ls);
        defer ls.deinit();
        ls.toLocal(self.resolver).rejectError("worker fetch", .{ .type_error = "ServiceWorker response failed" });
    }
};

pub fn intercept(frame: *Frame, input: Fetch.Input, opts: ?Fetch.InitOpts, exec: *const Execution) !?Promise {
    if (frame._session.services.scripts.items.len == 0) return null;
    const self = try forFrame(frame) orelse return null;
    const worker = self.controller orelse return null;
    if (worker.state != .activated) return null;
    const reg = worker.registration;
    const script = frame._session.services.find(frame.url) orelse return null;
    if (script.id != reg.id or !exec.isSameOrigin(reg.scope)) return null;
    const w = (worker.global orelse return null)._proto;
    if (!w.hasDirectListeners(w.asEventTarget(), "fetch", null)) return null;
    // Do not let an intercepted response relax origin/credentials checks.
    // Non-GET and cross-origin traffic still take the normal network path.
    const req = Request.init(input, opts, exec) catch return null;
    req.acquireRef();
    defer req.releaseRef(exec.page);
    if (req._method != .GET or !exec.isSameOrigin(req._url)) return null;
    if (req._signal) |signal| if (signal._aborted) return null;
    const resolver = exec.js.local.?.createPromiseResolver();
    const reply = try frame.arena.create(Reply);
    reply.* = .{ .page = exec, .worker = &w.js.execution, .resolver = try resolver.persist(), .signal = req._signal };
    {
        var ls: js.Local.Scope = undefined;
        w.js.localScope(&ls);
        defer ls.deinit();
        const event = try Event.initTrusted(comptime .wrap("fetch"), .{ .cancelable = true }, w._page);
        const obj = (try ls.local.zigValueToJs(event, .{})).toObject();
        const request = try Request.init(.{ .url = req._url }, null, &w.js.execution);
        _ = try obj.set("request", request, .{});
        _ = try obj.set("respondWith", ls.local.newCallback(Reply.respondWith, reply), .{});
        try w.dispatch(w.asEventTarget(), event, null, .{ .run_microtasks = false });
        reply.accepting = false;
    }
    if (!reply.called) {
        reply.resolver.release();
        return null;
    }
    return resolver.promise();
}

const testing = @import("../../testing.zig");
test "WebApi: service worker lifecycle" {
    try testing.htmlRunner("worker/service_lifecycle.html", .{ .timeout_ms = 5000 });
}
