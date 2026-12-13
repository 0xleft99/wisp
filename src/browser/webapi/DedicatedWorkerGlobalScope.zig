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

// The global object of a dedicated worker. Per the HTML spec this is the most
// derived interface of a dedicated worker's global, inheriting from
// WorkerGlobalScope (-> EventTarget). It is the actual JS global object (`self`);
// the WorkerGlobalScope base holds all of the state and implementation, reached
// here through `_proto`. Sites branch on `self instanceof DedicatedWorkerGlobalScope`
// to tell a worker apart from an iframe (e.g. Shopify's Web Pixel sandbox).

const std = @import("std");
const lp = @import("lightpanda");

const js = @import("../js/js.zig");

const Worker = @import("Worker.zig");
const WorkerGlobalScope = @import("WorkerGlobalScope.zig");

const MessageEvent = @import("event/MessageEvent.zig");

const DedicatedWorkerGlobalScope = @This();

pub const Proto = WorkerGlobalScope;

_proto: *WorkerGlobalScope,
_worker: *Worker,
_closed: bool = false,
_on_message: ?js.Function.Global = null,
_on_messageerror: ?js.Function.Global = null,

// Messages received before the worker script finished evaluating. Per the
// HTML spec, postMessage'd data is buffered while the worker is loading
// and delivered once the worker is ready (i.e. once onmessage can be set).
// Drained by drainPendingMessages, called from Worker.loadInitialScript
// after the initial script has been evaluated.
_pending_messages: std.ArrayList(?js.Value.Global) = .empty,

pub fn init(worker: *Worker, url: [:0]const u8) !*DedicatedWorkerGlobalScope {
    return WorkerGlobalScope.init(
        worker._arena.allocator(),
        url,
        .dedicated,
        DedicatedWorkerGlobalScope{
            ._worker = worker,
            ._proto = undefined,
        },
        worker._type == .module,
        worker._frame_id,
        worker._loader_id,
        worker._frame,
    );
}

pub fn deinit(self: *DedicatedWorkerGlobalScope) void {
    for (self._pending_messages.items) |maybe_data| {
        if (maybe_data) |d| {
            d.release();
        }
    }
    self._proto.deinit();
}

pub fn postMessage(self: *DedicatedWorkerGlobalScope, data: js.Value) !void {
    try self._worker.receiveMessage(data);
}

pub fn close(self: *DedicatedWorkerGlobalScope) void {
    if (self._closed) return;
    // Set this before reset so a finalizer that posts back sees a closed scope.
    self._closed = true;
    self._proto._session.idb.detachContext(self._proto.js);
    self._proto.js.scheduler.reset();
}

pub fn getOnMessage(self: *const DedicatedWorkerGlobalScope) ?js.Function.Global {
    return self._on_message;
}

pub fn setOnMessage(self: *DedicatedWorkerGlobalScope, setter: ?WorkerGlobalScope.FunctionSetter) void {
    self._on_message = WorkerGlobalScope.getFunctionFromSetter(setter);
}

pub fn getOnMessageError(self: *const DedicatedWorkerGlobalScope) ?js.Function.Global {
    return self._on_messageerror;
}

pub fn setOnMessageError(self: *DedicatedWorkerGlobalScope, setter: ?WorkerGlobalScope.FunctionSetter) void {
    self._on_messageerror = WorkerGlobalScope.getFunctionFromSetter(setter);
}

pub fn requestAnimationFrame(self: *DedicatedWorkerGlobalScope, cb: js.Function.Global, exec: *js.Execution) !u32 {
    return self._proto._timers.schedule(exec, cb, 5, .{
        .repeat = false,
        .params = &.{},
        .mode = .animation_frame,
        .name = "worker.requestAnimationFrame",
    });
}

pub fn cancelAnimationFrame(self: *DedicatedWorkerGlobalScope, id: u32) void {
    self._proto._timers.clear(id);
}

// Called internally by Worker when it wants to post a message to us
pub fn receiveMessage(self: *DedicatedWorkerGlobalScope, data: js.Value) !void {
    const cloned_data = try data.structuredClonePersist(self._proto.js);
    errdefer cloned_data.release();
    if (self._closed) {
        cloned_data.release();
        return;
    }

    if (!self._worker._script_loaded) {
        // Buffer until Worker.loadInitialScript calls drainPendingMessages.
        // Without this, postMessage'd data races against the worker's
        // script load: if onmessage hasn't been registered yet (because
        // the worker hasn't been evaluated), the dispatched event finds
        // no listener and the message is silently dropped.
        try self._pending_messages.append(self._proto.arena, cloned_data);
        return;
    }

    try self.scheduleMessage(cloned_data);
}

fn scheduleMessage(self: *DedicatedWorkerGlobalScope, cloned_data: ?js.Value.Global) !void {
    const wgs = self._proto;
    const session = wgs._session;

    const message_arena = try session.getArena(.tiny, "DedicatedWorkerGlobalScope.receiveMessage");
    errdefer message_arena.release();

    const callback = try message_arena.create(ReceiveMessageCallback);
    callback.* = .{
        .data = cloned_data,
        .worker_scope = self,
        .arena = message_arena,
    };

    try wgs.js.scheduler.add(callback, ReceiveMessageCallback.run, 0, .{
        .name = "WorkerGlobalScope.receiveMessage",
        .finalizer = ReceiveMessageCallback.cancelled,
    });
}

// Called by Worker.loadInitialScript once the initial script has been
// evaluated and onmessage has had a chance to be registered. Any messages
// that arrived while the worker was loading are scheduled for delivery in
// the order they were received.
pub fn drainPendingMessages(self: *DedicatedWorkerGlobalScope) void {
    for (self._pending_messages.items) |cloned_data| {
        self.scheduleMessage(cloned_data) catch |err| {
            lp.log.warn(.browser, "worker drain msg failed", .{ .err = err });
            if (cloned_data) |d| d.release();
        };
    }
    self._pending_messages.clearRetainingCapacity();
}

fn noteWorker(kind: []const u8) void {
    const Probe = struct {
        var n: u8 = 0;
    };
    if (Probe.n >= 8) return;
    Probe.n += 1;
    if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_WORKER {s}\n", .{kind});
}

fn tracePayload(kind: []const u8, wsg: *WorkerGlobalScope, data: js.Value.Global) void {
    const Probe = struct {
        var n: u8 = 0;
    };
    if (Probe.n >= 4) return;
    Probe.n += 1;

    var ls: js.Local.Scope = undefined;
    wsg.js.localScope(&ls);
    defer ls.deinit();

    const value = ls.toLocal(data);
    const raw = if (value.isString() != null)
        value.toStringSlice() catch return
    else
        value.toJson(value.local.call_arena) catch value.toStringSlice() catch return;
    var buf: [220]u8 = undefined;
    const n = @min(raw.len, buf.len);
    for (raw[0..n], 0..) |c, i| buf[i] = if (c < 32) ' ' else c;
    if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_WORKER {s} n={d} {s}\n", .{ kind, raw.len, buf[0..n] });
    if (raw.len > 180) {
        var path_buf: [40]u8 = undefined;
        const path = std.fmt.bufPrint(&path_buf, "/tmp/cf-wmsg-{d}.js", .{Probe.n}) catch return;
        const file = std.Io.Dir.cwd().createFile(lp.io, path, .{ .truncate = true }) catch return;
        defer file.close(lp.io);
        var wbuf: [1024]u8 = undefined;
        var writer = file.writer(lp.io, &wbuf);
        writer.interface.writeAll(raw) catch return;
        writer.end() catch return;
    }
}

const ReceiveMessageCallback = struct {
    data: ?js.Value.Global,
    arena: *lp.Arena,
    worker_scope: *DedicatedWorkerGlobalScope,

    fn cancelled(ctx: *anyopaque) void {
        const self: *ReceiveMessageCallback = @ptrCast(@alignCast(ctx));
        if (self.data) |d| {
            d.release();
        }
        self.deinit();
    }

    fn deinit(self: *ReceiveMessageCallback) void {
        self.arena.release();
    }

    fn run(ctx: *anyopaque) !?u32 {
        const self: *ReceiveMessageCallback = @ptrCast(@alignCast(ctx));
        defer self.deinit();

        const worker_scope = self.worker_scope;
        const wsg = worker_scope._proto;
        const target = wsg.asEventTarget();

        if (worker_scope._closed) {
            if (self.data) |d| d.release();
            return null;
        }

        // If data is null, structured clone failed - fire messageerror
        if (self.data == null) {
            const on_messageerror = worker_scope._on_messageerror;
            if (!wsg._event_manager.hasDirectListeners(target, "messageerror", on_messageerror)) {
                return null;
            }
            const event = (try MessageEvent.initTrusted(comptime .wrap("messageerror"), .{
                .bubbles = false,
                .cancelable = false,
            }, wsg._page)).asEvent();
            try wsg.dispatch(target, event, on_messageerror, .{});
            return null;
        }

        const on_message = worker_scope._on_message;

        // Check if there are any listeners before creating the event
        if (!wsg._event_manager.hasDirectListeners(target, "message", on_message)) {
            noteWorker("drop");
            self.data.?.release();
            return null;
        }
        noteWorker("deliver");
        tracePayload("data", wsg, self.data.?);

        // Dedicated-worker delivery leaves MessageEvent's origin null. The
        // getter serializes that as "". Chrome does the same for
        // Worker.postMessage; a real origin here makes the listener ignore
        // the message (Turnstile's worker only evals when origin === "").
        const event = (try MessageEvent.initTrusted(comptime .wrap("message"), .{
            .data = .{ .value = self.data.? },
            .origin = "",
            .bubbles = false,
            .cancelable = false,
        }, wsg._page)).asEvent();
        try wsg.dispatch(target, event, on_message, .{ .context = "worker.message" });
        // A handler that only queues a promise never replies unless this
        // context's microtasks and timers are drained before we leave.
        var ls: js.Local.Scope = undefined;
        wsg.js.localScope(&ls);
        defer ls.deinit();
        ls.local.runMacrotasks();
        return null;
    }
};

pub const JsApi = struct {
    pub const bridge = js.Bridge(DedicatedWorkerGlobalScope);

    pub const Meta = struct {
        pub const name = "DedicatedWorkerGlobalScope";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const postMessage = bridge.function(DedicatedWorkerGlobalScope.postMessage, .{});
    pub const close = bridge.function(DedicatedWorkerGlobalScope.close, .{});
    pub const onmessage = bridge.accessor(DedicatedWorkerGlobalScope.getOnMessage, DedicatedWorkerGlobalScope.setOnMessage, .{});
    pub const onmessageerror = bridge.accessor(DedicatedWorkerGlobalScope.getOnMessageError, DedicatedWorkerGlobalScope.setOnMessageError, .{});
    pub const requestAnimationFrame = bridge.function(DedicatedWorkerGlobalScope.requestAnimationFrame, .{});
    pub const cancelAnimationFrame = bridge.function(DedicatedWorkerGlobalScope.cancelAnimationFrame, .{});
};
