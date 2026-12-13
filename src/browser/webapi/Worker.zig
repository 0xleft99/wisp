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
const Transfer = @import("../../network/HttpClient.zig").Transfer;

const EventTarget = @import("EventTarget.zig");
const MessageEvent = @import("event/MessageEvent.zig");
const ErrorEvent = @import("event/ErrorEvent.zig");
const DedicatedWorkerGlobalScope = @import("DedicatedWorkerGlobalScope.zig");

const log = lp.log;

const Worker = @This();

pub const Proto = EventTarget;

pub const WorkerType = enum {
    classic,
    module,
    pub const js_enum_from_string = true;
};

// used by HttpClient when generating notification
// Ultimately used by CDP to generate request/loader ids.
_frame_id: u32,
_loader_id: u32,

_proto: *EventTarget,
_frame: *Frame,
_arena: *lp.Arena,
_worker_scope: *DedicatedWorkerGlobalScope,

_url: [:0]const u8,
_type: WorkerType = .classic,
_script_loaded: bool = false,
_terminated: bool = false,
_script_arena: ?*lp.Arena = null,
_script_buffer: std.ArrayList(u8) = .empty,
_http_transfer: ?*Transfer = null,

// Event handlers
_on_error: ?js.Function.Global = null,
_on_message: ?js.Function.Global = null,
_on_messageerror: ?js.Function.Global = null,

const WorkerOptions = struct {
    type: WorkerType = .classic,
};

pub fn init(url: []const u8, options: ?WorkerOptions, frame: *Frame) !*Worker {
    const session = frame._session;

    const arena = try session.getArena(.small, "Worker");
    errdefer arena.release();

    const resolved_url = try URL.resolve(arena.allocator(), frame.base(), url, .{ .encoding = frame.charset });
    const self = try frame._page.factory.eventTargetWithAllocator(arena.allocator(), Worker{
        ._arena = arena,
        ._proto = undefined,
        ._frame = frame,
        ._url = resolved_url,
        ._type = if (options) |o| o.type else .classic,
        ._worker_scope = undefined,
        ._frame_id = session.nextFrameId(),
        ._loader_id = session.nextLoaderId(),
    });
    const dedicated_worker = try DedicatedWorkerGlobalScope.init(self, resolved_url);
    errdefer dedicated_worker.deinit();

    self._worker_scope = dedicated_worker;
    try frame.trackWorker(self);

    if (session.load_resources.worker == false) {
        log.warnDisabledWorker();
        return self;
    }

    // blob: and data: scripts are already in memory. An HTTP transfer for them
    // is aborted as soon as the frame stops loading, so the script never runs.
    if (std.mem.startsWith(u8, resolved_url, "blob:") or std.mem.startsWith(u8, resolved_url, "data:")) {
        self._script_arena = try session.getArena(.large, "Worker.script");
        defer self.releaseScriptArena();
        const script = self.readSyntheticScript(resolved_url) catch |err| {
            log.err(.browser, "worker fetch error", .{ .url = resolved_url, .err = err });
            self._script_loaded = true;
            self.fireErrorEvent(@errorName(err), null);
            return self;
        };
        try self.loadInitialScript(script);
        return self;
    }

    self._script_arena = try session.getArena(.large, "Worker.script");
    errdefer self.releaseScriptArena();

    const transfer = frame.newRequest(.{
        .ctx = self,
        .method = .GET,
        .url = resolved_url,
        .frame_id = self._frame_id,
        .loader_id = self._loader_id,
        .resource_type = if (self._type == .module) .script else .worker,
        .origin = frame.origin,
        .request_mode = .same_origin,
        .credentials_mode = .same_origin,
        .header_callback = httpHeaderCallback,
        .data_callback = httpDataCallback,
        .done_callback = httpDoneCallback,
        .error_callback = httpErrorCallback,
        .shutdown_callback = httpShutdownCallback,
    }) catch |err| {
        log.err(.browser, "Worker request", .{ .url = resolved_url, .err = err });
        frame.removeWorker(self);
        return err;
    };

    // Held for deinit's abort; the done, error and shutdown callbacks clear
    // it. The shutdown one matters: Frame.deinit's abortOwner kills the
    // transfer before it deinits this worker, and deinit must not abort a
    // freed transfer.
    self._http_transfer = transfer;

    transfer.submit() catch |err| {
        log.err(.browser, "Worker request", .{ .url = resolved_url, .err = err });
        frame.removeWorker(self);
        return err;
    };
    return self;
}

fn readSyntheticScript(self: *Worker, url: []const u8) ![]const u8 {
    const arena = self._script_arena.?.allocator();
    if (std.mem.startsWith(u8, url, "data:")) {
        const parsed = try @import("../data_url.zig").parse(arena, url);
        return parsed.body;
    }
    const Blob = @import("Blob.zig");
    const key = url[0 .. std.mem.indexOfScalar(u8, url, '#') orelse url.len];
    if (!Blob.urlBelongsToOrigin(key, self._frame.origin)) return error.BlobNotFound;
    const entry = self._frame._page.blob_urls.get(key) orelse return error.BlobNotFound;
    return arena.dupe(u8, entry.blob._slice);
}

// Called from Frame.deinit when the frame is destroyed, so we don't need to
// remove from the frame's worker list.
pub fn deinit(self: *Worker) void {
    // No pending frame for workers, so we can abort all frames.
    if (self._http_transfer) |res| {
        res.cancel();
        self._http_transfer = null;
    }
    self.releaseScriptArena();
    self._worker_scope.deinit();
    self._arena.release();
}

pub fn asEventTarget(self: *Worker) *EventTarget {
    return self._proto;
}

fn httpHeaderCallback(transfer: *Transfer) !Transfer.HeaderResult {
    const self: *Worker = @ptrCast(@alignCast(transfer.req.ctx));

    const status = transfer.responseStatus() orelse return .abort;
    if (status < 200 or status >= 300) {
        log.warn(.browser, "Worker status", .{
            .url = self._url,
            .status = status,
        });
        return .abort;
    }

    if (transfer.getContentLength()) |cl| {
        try self._script_buffer.ensureTotalCapacityPrecise(self._script_arena.?.allocator(), cl);
    }

    return .proceed;
}

fn httpDataCallback(transfer: *Transfer, data: []const u8) !void {
    const self: *Worker = @ptrCast(@alignCast(transfer.req.ctx));
    try self._script_buffer.appendSlice(self._script_arena.?.allocator(), data);
}

fn httpDoneCallback(ctx: *anyopaque) !void {
    const self: *Worker = @ptrCast(@alignCast(ctx));
    self._http_transfer = null;
    defer self.releaseScriptArena();

    const url = self._url;
    const script = self._script_buffer.items;

    if (comptime lp.IS_DEBUG) {
        log.info(.browser, "worker fetch done", .{
            .url = url,
            .len = script.len,
        });
    }

    try self.loadInitialScript(script);
}

fn loadInitialScript(self: *Worker, script: []const u8) !void {
    const js_context = self._worker_scope._proto.js;

    if (js_context.env.terminatePending()) {
        return;
    }

    // Keep buffering throughout the entire outer eval (including any
    // runMacrotasks pumped by importScripts via the synchronous CDP path,
    // see WorkerGlobalScope.importScripts). The flip-and-drain happens
    // via defer so it runs after eval AND after the trailing
    // runMacrotasks below — by which point the outer script has had its
    // only chance to register onmessage. drainPendingMessages enqueues
    // messages in receive order, so pre-eval and during-eval messages
    // are delivered FIFO on the next runner tick, matching the spec.
    //
    // On eval-throw the defer still fires; the messages get scheduled
    // and then drop at the "no listener" check, mirroring the
    // httpErrorCallback path.
    defer {
        self._script_loaded = true;
        self._worker_scope.drainPendingMessages();
    }
    if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_WORKER script n={d} {s}\n", .{ script.len, self._url[0..@min(self._url.len, 80)] });
    if (script.len > 0 and script.len <= 2000) {
        if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_WORKER body {s}\n", .{script});
    }
    if (script.len > 400 and script.len <= 8000) {
        var path_buf: [64]u8 = undefined;
        const path = std.fmt.bufPrint(&path_buf, "/tmp/yb-worker-{d}.js", .{script.len}) catch "";
        if (path.len > 0) {
            const file = std.Io.Dir.cwd().createFile(lp.io, path, .{ .truncate = true }) catch null;
            if (file) |f| {
                defer f.close(lp.io);
                var wbuf: [1024]u8 = undefined;
                var writer = f.writer(lp.io, &wbuf);
                writer.interface.writeAll(script) catch {};
                writer.end() catch {};
            }
        }
    }

    var ls: js.Local.Scope = undefined;
    js_context.localScope(&ls);
    defer ls.deinit();

    var try_catch: js.TryCatch = undefined;
    try_catch.init(&ls.local);
    defer try_catch.deinit();

    // Classic workers evaluate the entry script as a classic script; module
    // workers (`new Worker(url, { type: "module" })`) instantiate it as a
    // module so top-level `import`/`export` work. Static imports load
    // synchronously through ScriptManagerBase (client.tick sync_wait).
    switch (self._type) {
        .classic => _ = ls.local.eval(script, self._url) catch |err| {
            if (js_context.env.terminatePending()) {
                return;
            }

            js_context.page.recordJsError(err);
            const caught = try_catch.caughtOrError(self._script_arena.?.allocator(), err);
            log.err(.browser, "worker script error", .{ .url = self._url, .caught = caught });
            self.fireErrorEvent(caught.exception orelse @errorName(err), null);
            return;
        },
        .module => js_context.module(false, &ls.local, script, self._url, true) catch |err| {
            if (js_context.env.terminatePending()) {
                return;
            }

            js_context.page.recordJsError(err);
            const caught = try_catch.caughtOrError(self._script_arena.?.allocator(), err);
            log.err(.browser, "worker module error", .{ .url = self._url, .caught = caught });
            self.fireErrorEvent(caught.exception orelse @errorName(err), null);
            return;
        },
    }

    ls.local.runMacrotasks();
}

fn httpShutdownCallback(ctx: *anyopaque) void {
    const self: *Worker = @ptrCast(@alignCast(ctx));
    self._http_transfer = null;
    self.releaseScriptArena();
}

fn httpErrorCallback(ctx: *anyopaque, err: anyerror) void {
    const self: *Worker = @ptrCast(@alignCast(ctx));
    self._http_transfer = null;
    self.releaseScriptArena();

    log.err(.browser, "worker fetch error", .{
        .url = self._url,
        .err = err,
    });

    // The worker will never load and onmessage will never be registered.
    // Drain any buffered messages so they get dispatched (and silently
    // dropped at the "no listener" check) rather than accumulating until
    // worker teardown. Future postMessages then schedule normally.
    self._script_loaded = true;
    self._worker_scope.drainPendingMessages();

    self.fireErrorEvent(@errorName(err), null);
}

fn releaseScriptArena(self: *Worker) void {
    const arena = self._script_arena orelse return;
    self._script_arena = null;
    self._script_buffer = .empty;
    arena.release();
}

// Fire an error event on the Worker object (parent context)
fn fireErrorEvent(self: *Worker, message: []const u8, error_value: ?js.Value.Global) void {
    self._fireErrorEvent(message, error_value) catch |err| {
        log.warn(.browser, "worker fire error", .{ .err = err, .message = message });
    };
}

fn _fireErrorEvent(self: *Worker, message: []const u8, error_value: ?js.Value.Global) !void {
    const frame = self._frame;
    const target = self.asEventTarget();
    const on_error = self._on_error;

    // Check if there are any listeners
    if (!frame._event_manager.hasDirectListeners(target, "error", on_error)) {
        if (error_value) |ev| ev.release();
        return;
    }

    const error_event = try ErrorEvent.initTrusted(comptime .wrap("error"), .{
        .@"error" = error_value,
        .message = message,
        .filename = self._url,
        .bubbles = false,
        .cancelable = true,
    }, frame._page);

    try frame._event_manager.dispatchDirect(target, error_event.asEvent(), on_error, .{
        .context = "Worker.onerror",
    });
}

pub fn terminate(self: *Worker) void {
    if (self._terminated) return;
    self._terminated = true;
    // Abort any pending script fetch. close() drops the worker's queued
    // tasks; page-side deliveries check _terminated and discard themselves.
    if (self._http_transfer) |resp| {
        resp.cancel();
        self._http_transfer = null;
    }
    self._worker_scope.close();
}

// Posts a message from the frame to the worker.
pub fn postMessage(self: *Worker, data: js.Value) !void {
    try self._worker_scope.receiveMessage(data);
}

// Called internally by DedicatedWorkerGlobalScope when it wants to post a message to us
pub fn receiveMessage(self: *Worker, data: js.Value) !void {
    const frame = self._frame;
    const cloned_data = try data.structuredClonePersist(frame.js);
    errdefer cloned_data.release();
    if (self._terminated) {
        cloned_data.release();
        return;
    }

    const message_arena = try frame.getArena(.tiny, "Worker.receiveMessage");
    errdefer message_arena.release();

    const callback = try message_arena.create(ReceiveMessageCallback);
    callback.* = .{
        .worker = self,
        .data = cloned_data,
        .arena = message_arena,
    };

    try frame.js.scheduler.add(callback, ReceiveMessageCallback.run, 0, .{
        .name = "Worker.receiveMessage",
        .finalizer = ReceiveMessageCallback.cancelled,
    });
}

pub fn getOnMessage(self: *const Worker) ?js.Function.Global {
    return self._on_message;
}

pub fn setOnMessage(self: *Worker, setter: ?FunctionSetter) void {
    self._on_message = getFunctionFromSetter(setter);
}

pub fn getOnMessageError(self: *const Worker) ?js.Function.Global {
    return self._on_messageerror;
}

pub fn setOnMessageError(self: *Worker, setter: ?FunctionSetter) void {
    self._on_messageerror = getFunctionFromSetter(setter);
}

pub fn getOnError(self: *const Worker) ?js.Function.Global {
    return self._on_error;
}

pub fn setOnError(self: *Worker, setter: ?FunctionSetter) void {
    self._on_error = getFunctionFromSetter(setter);
}

const FunctionSetter = union(enum) {
    func: js.Function.Global,
    anything: js.Value,
};

fn getFunctionFromSetter(setter_: ?FunctionSetter) ?js.Function.Global {
    const setter = setter_ orelse return null;
    return switch (setter) {
        .func => |func| func,
        .anything => null,
    };
}

fn tracePageReply(frame: *Frame, data: js.Value.Global) void {
    const Probe = struct {
        var n: u8 = 0;
    };
    if (Probe.n >= 8) return;
    Probe.n += 1;

    var ls: js.Local.Scope = undefined;
    frame.js.localScope(&ls);
    defer ls.deinit();

    const value = ls.toLocal(data);
    const raw = if (value.isString() != null)
        value.toStringSlice() catch return
    else
        value.toJson(value.local.call_arena) catch value.toStringSlice() catch return;
    var buf: [700]u8 = undefined;
    const n = @min(raw.len, buf.len);
    for (raw[0..n], 0..) |c, i| buf[i] = if (c < 32) ' ' else c;
    if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_WORKER reply n={d} {s}\n", .{ raw.len, buf[0..n] });
}

const ReceiveMessageCallback = struct {
    data: js.Value.Global,
    arena: *lp.Arena,
    worker: *Worker,

    fn cancelled(ctx: *anyopaque) void {
        const self: *ReceiveMessageCallback = @ptrCast(@alignCast(ctx));
        self.data.release();
        self.deinit();
    }

    fn deinit(self: *ReceiveMessageCallback) void {
        self.arena.release();
    }

    fn run(ctx: *anyopaque) !?u32 {
        const self: *ReceiveMessageCallback = @ptrCast(@alignCast(ctx));
        defer self.deinit();

        const worker = self.worker;
        const frame = worker._frame;
        const target = worker.asEventTarget();
        const data = self.data;

        if (worker._terminated) {
            data.release();
            return null;
        }

        const on_message = worker._on_message;

        // Check if there are any listeners before creating the event
        if (!frame._event_manager.hasDirectListeners(target, "message", on_message)) {
            data.release();
            return null;
        }

        tracePageReply(frame, data);

        // The Worker object sees the same null origin as the worker global.
        // Serializing the document origin here makes the page drop the reply.
        const event = (try MessageEvent.initTrusted(comptime .wrap("message"), .{
            .data = .{ .value = data },
            .origin = "",
            .bubbles = false,
            .cancelable = false,
        }, frame._page)).asEvent();

        try frame._event_manager.dispatchDirect(target, event, on_message, .{ .context = "Worker.receiveMessage" });

        return null;
    }
};

pub const JsApi = struct {
    pub const bridge = js.Bridge(Worker);

    pub const Meta = struct {
        pub const name = "Worker";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(Worker.init, .{});

    pub const terminate = bridge.function(Worker.terminate, .{});
    pub const postMessage = bridge.function(Worker.postMessage, .{});

    pub const onmessage = bridge.accessor(Worker.getOnMessage, Worker.setOnMessage, .{});
    pub const onmessageerror = bridge.accessor(Worker.getOnMessageError, Worker.setOnMessageError, .{});
    pub const onerror = bridge.accessor(Worker.getOnError, Worker.setOnError, .{});
};

const testing = @import("../../testing.zig");
test "WebApi: Worker" {
    testing.silenceLog(&.{.http});

    // Worker tests chain a worker-script fetch with a dynamic-import fetch
    // and a cross-context postMessage. The default 2 s assertion budget can
    // blow up on TSAN CI; give it more room.
    try testing.htmlRunner("worker", .{ .timeout_ms = 8000 });
}
