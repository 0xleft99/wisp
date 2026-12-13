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
// but WITHOUT any WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

const lp = @import("lightpanda");

const js = @import("../../js/js.zig");
const Frame = @import("../../Frame.zig");

const Event = @import("../Event.zig");
const EventTarget = @import("../EventTarget.zig");
const UIEvent = @import("UIEvent.zig");

const String = lp.String;

pub fn registerTypes() []const type {
    return &.{ TouchEvent, Touch, TouchList };
}

pub const Touch = struct {
    _identifier: i32 = 0,
    _client_x: f64 = 0,
    _client_y: f64 = 0,
    _page_x: f64 = 0,
    _page_y: f64 = 0,
    _screen_x: f64 = 0,
    _screen_y: f64 = 0,
    _radius_x: f64 = 1,
    _radius_y: f64 = 1,
    _rotation_angle: f64 = 0,
    _force: f64 = 1,
    _target: ?*EventTarget = null,

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Touch);

        pub const Meta = struct {
            pub const name = "Touch";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const identifier = bridge.accessor(Touch.getIdentifier, null, .{});
        pub const clientX = bridge.accessor(Touch.getClientX, null, .{});
        pub const clientY = bridge.accessor(Touch.getClientY, null, .{});
        pub const pageX = bridge.accessor(Touch.getPageX, null, .{});
        pub const pageY = bridge.accessor(Touch.getPageY, null, .{});
        pub const screenX = bridge.accessor(Touch.getScreenX, null, .{});
        pub const screenY = bridge.accessor(Touch.getScreenY, null, .{});
        pub const radiusX = bridge.accessor(Touch.getRadiusX, null, .{});
        pub const radiusY = bridge.accessor(Touch.getRadiusY, null, .{});
        pub const rotationAngle = bridge.accessor(Touch.getRotationAngle, null, .{});
        pub const force = bridge.accessor(Touch.getForce, null, .{});
        pub const target = bridge.accessor(Touch.getTarget, null, .{});
    };

    pub fn getIdentifier(self: *const Touch) i32 {
        return self._identifier;
    }
    pub fn getClientX(self: *const Touch) f64 {
        return self._client_x;
    }
    pub fn getClientY(self: *const Touch) f64 {
        return self._client_y;
    }
    pub fn getPageX(self: *const Touch) f64 {
        return self._page_x;
    }
    pub fn getPageY(self: *const Touch) f64 {
        return self._page_y;
    }
    pub fn getScreenX(self: *const Touch) f64 {
        return self._screen_x;
    }
    pub fn getScreenY(self: *const Touch) f64 {
        return self._screen_y;
    }
    pub fn getRadiusX(self: *const Touch) f64 {
        return self._radius_x;
    }
    pub fn getRadiusY(self: *const Touch) f64 {
        return self._radius_y;
    }
    pub fn getRotationAngle(self: *const Touch) f64 {
        return self._rotation_angle;
    }
    pub fn getForce(self: *const Touch) f64 {
        return self._force;
    }
    pub fn getTarget(self: *const Touch) ?*EventTarget {
        return self._target;
    }
};

pub const TouchList = struct {
    _items: []*Touch = &.{},

    pub fn getLength(self: *const TouchList) u32 {
        return @intCast(self._items.len);
    }

    pub fn item(self: *const TouchList, index: u32) ?*Touch {
        if (index >= self._items.len) return null;
        return self._items[index];
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(TouchList);

        pub const Meta = struct {
            pub const name = "TouchList";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const length = bridge.accessor(TouchList.getLength, null, .{});
        pub const item = bridge.function(TouchList.item, .{});
        pub const @"[]" = bridge.indexed(TouchList.item, getIndexes, .{ .null_as_undefined = true });

        fn getIndexes(self: *TouchList, exec: *const js.Execution) !js.Array {
            const len = self.getLength();
            var arr = exec.js.local.?.newArray(len);
            for (0..len) |i| {
                _ = try arr.set(@intCast(i), i, .{});
            }
            return arr;
        }
    };
};

const TouchEvent = @This();

pub const Proto = UIEvent;

_proto: *UIEvent,
_alt_key: bool = false,
_meta_key: bool = false,
_ctrl_key: bool = false,
_shift_key: bool = false,
_touches: *TouchList,
_target_touches: *TouchList,
_changed_touches: *TouchList,

pub const TouchEventOptions = struct {
    altKey: bool = false,
    clientX: f64 = 0,
    clientY: f64 = 0,
    ctrlKey: bool = false,
    ended: bool = false,
    metaKey: bool = false,
    screenX: f64 = 0,
    screenY: f64 = 0,
    shiftKey: bool = false,
    target: ?*EventTarget = null,
};

pub const Options = Event.inheritOptions(
    TouchEvent,
    TouchEventOptions,
);

pub fn init(typ: []const u8, _opts: ?Options, frame: *Frame) !*TouchEvent {
    return initWithTrusted(typ, _opts, false, frame);
}

pub fn initTrusted(typ: []const u8, _opts: ?Options, frame: *Frame) !*TouchEvent {
    return initWithTrusted(typ, _opts, true, frame);
}

fn initWithTrusted(typ: []const u8, _opts: ?Options, trusted: bool, frame: *Frame) !*TouchEvent {
    const arena = try frame.getArena(.tiny, "TouchEvent");
    errdefer arena.release();
    const type_string = try String.init(arena.allocator(), typ, .{});

    const opts = _opts orelse Options{};
    const lists = try makeTouchLists(frame, opts);

    const event = try frame._factory.uiEvent(
        arena,
        type_string,
        TouchEvent{
            ._proto = undefined,
            ._alt_key = opts.altKey,
            ._meta_key = opts.metaKey,
            ._ctrl_key = opts.ctrlKey,
            ._shift_key = opts.shiftKey,
            ._touches = lists.touches,
            ._target_touches = lists.target_touches,
            ._changed_touches = lists.changed_touches,
        },
    );

    Event.populatePrototypes(event, opts, trusted);
    return event;
}

fn makeTouchLists(frame: *Frame, opts: Options) !struct { touches: *TouchList, target_touches: *TouchList, changed_touches: *TouchList } {
    const touch = try frame._factory.create(Touch{
        ._identifier = 0,
        ._client_x = opts.clientX,
        ._client_y = opts.clientY,
        ._page_x = opts.clientX,
        ._page_y = opts.clientY,
        ._screen_x = opts.screenX,
        ._screen_y = opts.screenY,
        ._force = if (opts.ended) 0 else 1,
        ._target = opts.target,
    });
    const one = try frame._factory.storageAllocator().alloc(*Touch, 1);
    one[0] = touch;
    const changed = try frame._factory.create(TouchList{ ._items = one });
    if (opts.ended) {
        const empty = try frame._factory.create(TouchList{});
        return .{ .touches = empty, .target_touches = empty, .changed_touches = changed };
    }
    return .{ .touches = changed, .target_touches = changed, .changed_touches = changed };
}

pub fn asEvent(self: *TouchEvent) *Event {
    return self._proto.asEvent();
}

pub fn getClientX(self: *const TouchEvent) f64 {
    if (self._changed_touches.item(0)) |touch| return touch._client_x;
    return 0;
}

pub fn getClientY(self: *const TouchEvent) f64 {
    if (self._changed_touches.item(0)) |touch| return touch._client_y;
    return 0;
}

pub fn getPageX(self: *const TouchEvent) f64 {
    return self.getClientX();
}

pub fn getPageY(self: *const TouchEvent) f64 {
    return self.getClientY();
}

pub fn getTouches(self: *const TouchEvent) *TouchList {
    return self._touches;
}

pub fn getTargetTouches(self: *const TouchEvent) *TouchList {
    return self._target_touches;
}

pub fn getChangedTouches(self: *const TouchEvent) *TouchList {
    return self._changed_touches;
}

pub fn getAltKey(self: *const TouchEvent) bool {
    return self._alt_key;
}

pub fn getMetaKey(self: *const TouchEvent) bool {
    return self._meta_key;
}

pub fn getCtrlKey(self: *const TouchEvent) bool {
    return self._ctrl_key;
}

pub fn getShiftKey(self: *const TouchEvent) bool {
    return self._shift_key;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(TouchEvent);

    pub const Meta = struct {
        pub const name = "TouchEvent";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(TouchEvent.init, .{});
    pub const clientX = bridge.accessor(TouchEvent.getClientX, null, .{});
    pub const clientY = bridge.accessor(TouchEvent.getClientY, null, .{});
    pub const pageX = bridge.accessor(TouchEvent.getPageX, null, .{});
    pub const pageY = bridge.accessor(TouchEvent.getPageY, null, .{});
    pub const touches = bridge.accessor(TouchEvent.getTouches, null, .{});
    pub const targetTouches = bridge.accessor(TouchEvent.getTargetTouches, null, .{});
    pub const changedTouches = bridge.accessor(TouchEvent.getChangedTouches, null, .{});
    pub const altKey = bridge.accessor(TouchEvent.getAltKey, null, .{});
    pub const metaKey = bridge.accessor(TouchEvent.getMetaKey, null, .{});
    pub const ctrlKey = bridge.accessor(TouchEvent.getCtrlKey, null, .{});
    pub const shiftKey = bridge.accessor(TouchEvent.getShiftKey, null, .{});
};
