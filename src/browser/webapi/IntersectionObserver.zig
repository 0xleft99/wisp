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

const Page = @import("../Page.zig");
const Frame = @import("../Frame.zig");

const Node = @import("Node.zig");
const Element = @import("Element.zig");
const DOMRect = @import("DOMRect.zig");

const log = lp.log;

pub fn registerTypes() []const type {
    return &.{
        IntersectionObserver,
        IntersectionObserverEntry,
    };
}

const IntersectionObserver = @This();

_rc: lp.RC = .{},
_arena: *lp.Arena,
_callback: js.Function.Global,
_observing: std.ArrayList(*Element) = .empty,
_root: ?*Element = null,
_root_margin: [4]Margin,
_threshold: []const f64 = &.{0.0},
_pending_entries: std.ArrayList(*IntersectionObserverEntry) = .empty,
// A target remains observed across threshold and viewport transitions.
_tracked: std.AutoHashMapUnmanaged(*Element, ?State) = .{},

// Shared zero rect (plain values) for non-intersecting elements. Materialized
// into a DOMRect only if it ends up on a delivered entry.
const zero_rect: DOMRect.Data = .{};

pub const ObserverInit = struct {
    root: ?*Node = null,
    rootMargin: ?[]const u8 = null,
    threshold: Threshold = .{ .scalar = 0.0 },

    const Threshold = union(enum) {
        scalar: f64,
        array: []const f64,
    };
};

pub fn init(callback: js.Function.Global, options: ?ObserverInit, frame: *Frame) !*IntersectionObserver {
    const arena = try frame.getArena(.small, "IntersectionObserver");
    errdefer arena.release();

    const opts = options orelse ObserverInit{};
    const root_margin = try parseMargin(opts.rootMargin orelse "0px");

    const threshold = switch (opts.threshold) {
        .scalar => |s| blk: {
            const arr = try arena.alloc(f64, 1);
            arr[0] = s;
            break :blk arr;
        },
        .array => |arr| try arena.dupe(f64, if (arr.len == 0) &.{0} else arr),
    };

    for (threshold) |value| {
        if (!std.math.isFinite(value) or value < 0 or value > 1) return error.RangeError;
    }
    std.mem.sort(f64, threshold, {}, std.sort.asc(f64));

    const root: ?*Element = blk: {
        const root_opt = opts.root orelse break :blk null;
        switch (root_opt._type) {
            .element => break :blk root_opt.subtype(Element),
            .document => {
                // not strictly correct, `null` means the viewport, not the
                // entire document, but since we don't render anything, this
                // should be fine.
                break :blk null;
            },
            else => return error.TypeError,
        }
    };

    const self = try arena.create(IntersectionObserver);
    self.* = .{
        ._arena = arena,
        ._callback = callback,
        ._root = root,
        ._root_margin = root_margin,
        ._threshold = threshold,
    };
    return self;
}

pub fn deinit(self: *IntersectionObserver, page: *Page) void {
    self._callback.release();
    for (self._pending_entries.items) |entry| {
        // These were never handed to v8, they do not have a corresponding
        // FinalizerCallback. We 100% own them.
        entry.deinit(page);
    }
    self._arena.release();
}

pub fn releaseRef(self: *IntersectionObserver, page: *Page) void {
    self._rc.release(self, page);
}

pub fn acquireRef(self: *IntersectionObserver) void {
    self._rc.acquire();
}

pub fn observe(self: *IntersectionObserver, target: *Element, frame: *Frame) !void {
    // Check if already observing this target
    for (self._observing.items) |elem| {
        if (elem == target) {
            return;
        }
    }

    try self._observing.append(self._arena.allocator(), target);
    if (self._observing.items.len == 1) {
        try Frame.observers.registerIntersectionObserver(frame, self);
    }

    try self._tracked.put(self._arena.allocator(), target, null);

    // Check intersection for this new target and schedule delivery
    try self.checkIntersection(target, frame);
    if (self._pending_entries.items.len > 0) {
        try Frame.observers.scheduleIntersectionDelivery(frame);
    }
}

pub fn unobserve(self: *IntersectionObserver, target: *Element, frame: *Frame) void {
    const original_length = self._observing.items.len;
    for (self._observing.items, 0..) |elem, i| {
        if (elem == target) {
            _ = self._observing.swapRemove(i);
            _ = self._tracked.remove(target);

            // Remove any pending entries for this target.
            // Entries will be cleaned up by V8 GC via the finalizer.
            var j: usize = 0;
            while (j < self._pending_entries.items.len) {
                if (self._pending_entries.items[j]._target == target) {
                    const entry = self._pending_entries.swapRemove(j);
                    entry.deinit(frame._page);
                } else {
                    j += 1;
                }
            }
            break;
        }
    }

    if (original_length > 0 and self._observing.items.len == 0) {
        Frame.observers.unregisterIntersectionObserver(frame, self);
    }
}

// Drops every observation without touching the frame's observer list
pub fn reset(self: *IntersectionObserver, page: *Page) void {
    for (self._pending_entries.items) |entry| {
        entry.deinit(page);
    }
    self._pending_entries.clearRetainingCapacity();
    self._tracked.clearRetainingCapacity();
    self._observing.clearRetainingCapacity();
}

pub fn disconnect(self: *IntersectionObserver, frame: *Frame) void {
    const registered = self._observing.items.len > 0;
    self.reset(frame._page);
    if (registered) {
        Frame.observers.unregisterIntersectionObserver(frame, self);
    }
}

pub fn takeRecords(self: *IntersectionObserver, frame: *Frame) ![]*IntersectionObserverEntry {
    const entries = try frame.local_arena.dupe(*IntersectionObserverEntry, self._pending_entries.items);
    self._pending_entries.clearRetainingCapacity();
    return entries;
}

const Margin = struct { value: f64, percent: bool };
const State = struct { intersecting: bool, index: usize };

fn parseMargin(raw: []const u8) ![4]Margin {
    var result: [4]Margin = undefined;
    var parts = std.mem.tokenizeAny(u8, raw, &std.ascii.whitespace);
    var count: usize = 0;
    while (parts.next()) |part| {
        if (count == 4) return error.SyntaxError;
        const percent = std.mem.endsWith(u8, part, "%");
        if (!percent and !std.ascii.endsWithIgnoreCase(part, "px")) return error.SyntaxError;
        const size: usize = if (percent) 1 else 2;
        const value = std.fmt.parseFloat(f64, part[0 .. part.len - size]) catch return error.SyntaxError;
        if (!std.math.isFinite(value)) return error.SyntaxError;
        result[count] = .{ .value = value, .percent = percent };
        count += 1;
    }
    if (count == 0) return error.SyntaxError;
    if (count == 1) result[1] = result[0];
    if (count < 3) result[2] = result[0];
    if (count < 4) result[3] = result[1];
    return result;
}

fn overlap(a: DOMRect.Data, b: DOMRect.Data) ?DOMRect.Data {
    const left = @max(a.x, b.x);
    const top = @max(a.y, b.y);
    const right = @min(a.x + a.width, b.x + b.width);
    const bottom = @min(a.y + a.height, b.y + b.height);
    // Edge-adjacent boxes intersect even when the overlap has zero area.
    if (right < left or bottom < top) return null;
    return .{ .x = left, .y = top, .width = right - left, .height = bottom - top };
}

fn clipped(target: *Element, root: ?*Element, bounds: DOMRect.Data, rect: DOMRect.Data, frame: *Frame) ?DOMRect.Data {
    if (!target.asNode().isConnected() or !target.checkVisibilityCached(null, frame, .materialize)) return null;
    var visible = overlap(rect, bounds) orelse return null;
    var parent = target.asNode().parentElement();
    while (parent) |el| : (parent = el.asNode().parentElement()) {
        if (el == root) return visible;
        const overflow = frame._style_manager.layoutBox(el).overflow orelse continue;
        if (std.ascii.eqlIgnoreCase(overflow, "visible")) continue;
        visible = overlap(visible, el.boundingClientRectValues(frame)) orelse return null;
    }
    return if (root == null) visible else null;
}

fn viewportBounds(frame: *Frame) DOMRect.Data {
    const viewport = frame.frameViewport();
    return .{ .width = @floatFromInt(viewport.width), .height = @floatFromInt(viewport.height) };
}

pub fn inViewport(target: *Element, frame: *Frame) bool {
    return clipped(target, null, viewportBounds(frame), target.boundingClientRectValues(frame), frame) != null;
}

fn calculateIntersection(self: *IntersectionObserver, target: *Element, frame: *Frame) IntersectionData {
    const rect = target.boundingClientRectValues(frame);
    var bounds = if (self._root) |root| root.boundingClientRectValues(frame) else viewportBounds(frame);
    var px: [4]f64 = undefined;
    for (self._root_margin, 0..) |m, i| px[i] = if (m.percent) bounds.width * m.value / 100 else m.value;
    bounds.x -= px[3];
    bounds.y -= px[0];
    bounds.width += px[1] + px[3];
    bounds.height += px[0] + px[2];
    const intersection = clipped(target, self._root, bounds, rect, frame);
    const area = rect.width * rect.height;
    const visible = intersection orelse zero_rect;
    return .{
        .is_intersecting = intersection != null,
        .intersection_ratio = if (area > 0) std.math.clamp(visible.width * visible.height / area, 0, 1) else if (intersection != null) 1 else 0,
        .intersection_rect = visible,
        .bounding_client_rect = rect,
        .root_bounds = bounds,
    };
}

const IntersectionData = struct {
    is_intersecting: bool,
    intersection_ratio: f64,
    intersection_rect: DOMRect.Data,
    bounding_client_rect: DOMRect.Data,
    root_bounds: DOMRect.Data,
};

fn checkIntersection(self: *IntersectionObserver, target: *Element, frame: *Frame) !void {
    const previous = self._tracked.getPtr(target) orelse return;
    const data = self.calculateIntersection(target, frame);
    var index: usize = 0;
    while (index < self._threshold.len and self._threshold[index] <= data.intersection_ratio) index += 1;
    if (previous.*) |last| {
        if (last.index == index and last.intersecting == data.is_intersecting) return;
    }
    const arena = try frame.getArena(.tiny, "IntersectionObserverEntry");
    errdefer arena.release();

    const entry = try arena.create(IntersectionObserverEntry);
    entry.* = .{
        ._arena = arena,
        ._target = target,
        ._time = frame.window._performance.now(),
        ._is_intersecting = data.is_intersecting,
        ._root_bounds = try DOMRect.create(data.root_bounds, frame._factory),
        ._intersection_rect = try DOMRect.create(data.intersection_rect, frame._factory),
        ._bounding_client_rect = try DOMRect.create(data.bounding_client_rect, frame._factory),
        ._intersection_ratio = data.intersection_ratio,
    };
    try self._pending_entries.append(self._arena.allocator(), entry);
    previous.* = .{ .index = index, .intersecting = data.is_intersecting };
}

pub fn checkIntersections(self: *IntersectionObserver, frame: *Frame) !void {
    if (self._observing.items.len == 0) {
        return;
    }

    for (self._observing.items) |target| {
        try self.checkIntersection(target, frame);
    }

    if (self._pending_entries.items.len > 0) {
        try Frame.observers.scheduleIntersectionDelivery(frame);
    }
}

pub fn deliverEntries(self: *IntersectionObserver, frame: *Frame) !void {
    if (self._pending_entries.items.len == 0) {
        return;
    }

    const entries = try self.takeRecords(frame);
    var caught: js.TryCatch.Caught = .{};

    var ls: js.Local.Scope = undefined;
    frame.js.localScope(&ls);
    defer ls.deinit();

    ls.toLocal(self._callback).tryCall(void, .{ entries, self }, &caught) catch |err| {
        log.err(.frame, "IntsctObserver.deliverEntries", .{ .err = err, .caught = caught });
        return err;
    };
}

pub const IntersectionObserverEntry = struct {
    _rc: lp.RC = .{},
    _arena: *lp.Arena,
    _time: f64,
    _target: *Element,
    _bounding_client_rect: *DOMRect,
    _intersection_rect: *DOMRect,
    _root_bounds: *DOMRect,
    _intersection_ratio: f64,
    _is_intersecting: bool,

    pub fn deinit(self: *IntersectionObserverEntry, _: *Page) void {
        self._arena.release();
    }

    pub fn releaseRef(self: *IntersectionObserverEntry, page: *Page) void {
        self._rc.release(self, page);
    }

    pub fn acquireRef(self: *IntersectionObserverEntry) void {
        self._rc.acquire();
    }

    pub fn getTarget(self: *const IntersectionObserverEntry) *Element {
        return self._target;
    }

    pub fn getTime(self: *const IntersectionObserverEntry) f64 {
        return self._time;
    }

    pub fn getBoundingClientRect(self: *const IntersectionObserverEntry) *DOMRect {
        return self._bounding_client_rect;
    }

    pub fn getIntersectionRect(self: *const IntersectionObserverEntry) *DOMRect {
        return self._intersection_rect;
    }

    pub fn getRootBounds(self: *const IntersectionObserverEntry) ?*DOMRect {
        return self._root_bounds;
    }

    pub fn getIntersectionRatio(self: *const IntersectionObserverEntry) f64 {
        return self._intersection_ratio;
    }

    pub fn getIsIntersecting(self: *const IntersectionObserverEntry) bool {
        return self._is_intersecting;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(IntersectionObserverEntry);

        pub const Meta = struct {
            pub const name = "IntersectionObserverEntry";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const target = bridge.accessor(IntersectionObserverEntry.getTarget, null, .{});
        pub const time = bridge.accessor(IntersectionObserverEntry.getTime, null, .{});
        pub const boundingClientRect = bridge.accessor(IntersectionObserverEntry.getBoundingClientRect, null, .{});
        pub const intersectionRect = bridge.accessor(IntersectionObserverEntry.getIntersectionRect, null, .{});
        pub const rootBounds = bridge.accessor(IntersectionObserverEntry.getRootBounds, null, .{});
        pub const intersectionRatio = bridge.accessor(IntersectionObserverEntry.getIntersectionRatio, null, .{});
        pub const isIntersecting = bridge.accessor(IntersectionObserverEntry.getIsIntersecting, null, .{});
    };
};

pub const JsApi = struct {
    pub const bridge = js.Bridge(IntersectionObserver);

    pub const Meta = struct {
        pub const name = "IntersectionObserver";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(init, .{});

    pub const observe = bridge.function(IntersectionObserver.observe, .{});
    pub const unobserve = bridge.function(IntersectionObserver.unobserve, .{});
    pub const disconnect = bridge.function(IntersectionObserver.disconnect, .{});
    pub const takeRecords = bridge.function(IntersectionObserver.takeRecords, .{});
};

const testing = @import("../../testing.zig");

// Infinite scroll: the callback observes a fresh sentinel, which we report as
// intersecting the moment it is attached, so the page never settles on its own.
// Old sentinels stay observed (_tracked keeps them from re-firing) so that the
// observer stays registered on the frame for as long as it is alive. `deferred`
// re-observes from a timer, one delivery per macrotask tick, the way a
// fetch-driven pager behaves; otherwise the chain never leaves the microtask
// checkpoint.
fn observeSentinelChain(frame: *Frame, comptime deferred: bool) !void {
    var ls: js.Local.Scope = undefined;
    frame.js.localScope(&ls);
    defer ls.deinit();

    try ls.local.eval(
        \\(function(deferred) {
        \\  const list = document.createElement('div');
        \\  (document.documentElement || document).appendChild(list);
        \\  const observe = () => {
        \\    const child = document.createElement('div');
        \\    child.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px';
        \\    io.observe(list.appendChild(child));
        \\  };
        \\  const io = new IntersectionObserver((entries) => {
        \\    for (const entry of entries) {
        \\      if (!entry.isIntersecting) continue;
        \\      if (deferred) setTimeout(observe, 0); else observe();
        \\    }
        \\  });
        \\  observe();
        \\})(
    ++ (if (deferred) "true" else "false") ++ ")", null);

    frame.js.env.runMicrotasks();
    try frame.js.env.runMacrotasks();
    try testing.expect(frame._intersection.last_delivery_ms != 0);
}

// Nested zero-delay timers are clamped to 4ms past a nesting depth of five, so
// a yielding chain needs real time to pass between ticks.
fn tick(frame: *Frame) !void {
    lp.io.sleep(.fromMilliseconds(5), .awake) catch {};
    frame.js.env.runMicrotasks();
    try frame.js.env.runMacrotasks();
}

fn tickUntilDisconnected(frame: *Frame) !void {
    for (0..200) |_| {
        try tick(frame);
        if (!Frame.observers.hasIntersectionObservers(frame)) break;
    }
}

test "WebApi: synchronous IntersectionObserver chain is disconnected" {
    testing.silenceLog(&.{.frame});

    const frame = try testing.createFrame();
    defer testing.test_session.closeAllPages();

    try observeSentinelChain(frame, false);
    try tickUntilDisconnected(frame);

    try testing.expectEqual(false, Frame.observers.hasIntersectionObservers(frame));
    try testing.expectEqual(true, frame._intersection.runaway);
    try testing.expect(frame._intersection.burst_deliveries > Frame.observers.INTERSECTION_BURST_LIMIT);
}

test "WebApi: IntersectionObserver burst older than the limit is disconnected" {
    testing.silenceLog(&.{.frame});

    const frame = try testing.createFrame();
    defer testing.test_session.closeAllPages();

    try observeSentinelChain(frame, true);
    frame._intersection.burst_start_ms -|= Frame.observers.INTERSECTION_RUNAWAY_MS + 1;
    // Drive the next scheduled delivery explicitly. Timer dispatch is a
    // separate mechanism; wall-clock sleeps made this boundary flaky.
    try Frame.observers.scheduleIntersectionDelivery(frame);
    Frame.observers.deliverIntersections(frame);
    try testing.expectEqual(false, Frame.observers.hasIntersectionObservers(frame));
    try testing.expectEqual(true, frame._intersection.runaway);
    try testing.expect(frame._intersection.burst_deliveries <= Frame.observers.INTERSECTION_BURST_LIMIT);
}

test "WebApi: IntersectionObserver delivery after a quiet gap starts a new burst" {
    const frame = try testing.createFrame();
    defer testing.test_session.closeAllPages();

    try observeSentinelChain(frame, true);

    // An old burst that went quiet: its age must not count against what follows.
    frame._intersection.burst_start_ms -|= Frame.observers.INTERSECTION_RUNAWAY_MS + 1;
    frame._intersection.last_delivery_ms -|= Frame.observers.INTERSECTION_QUIET_MS + 1;
    const stale_start = frame._intersection.burst_start_ms;

    try Frame.observers.scheduleIntersectionDelivery(frame);
    Frame.observers.deliverIntersections(frame);

    try testing.expectEqual(true, Frame.observers.hasIntersectionObservers(frame));
    try testing.expectEqual(false, frame._intersection.runaway);
    try testing.expectEqual(1, frame._intersection.burst_deliveries);
    try testing.expect(frame._intersection.burst_start_ms > stale_start);
}

test "WebApi: IntersectionObserver" {
    try testing.htmlRunner("intersection_observer", .{});
}

test "IntersectionObserver: overlap, adjacent edges and margins" {
    const rect = DOMRect.Data{ .width = 100, .height = 80 };
    try std.testing.expectEqual(40.0, overlap(rect, .{ .y = 40, .height = 80, .width = 20 }).?.height);
    try std.testing.expectEqual(0.0, overlap(rect, .{ .x = 100 }).?.width);
    try std.testing.expect(overlap(rect, .{ .x = 101 }) == null);
    const margins = try parseMargin("5% -3px 8px");
    try std.testing.expect(margins[0].percent);
    try std.testing.expectEqual(-3.0, margins[3].value);
    try std.testing.expectError(error.SyntaxError, parseMargin("bad"));
}
