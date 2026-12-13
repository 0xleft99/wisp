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

const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const EventTarget = @import("EventTarget.zig");
const fingerprint = @import("../fingerprint.zig");
const sdk_trace = @import("../sdk_trace.zig");
const display = @import("../display.zig");

pub fn registerTypes() []const type {
    return &.{
        Screen,
        Orientation,
    };
}

const Screen = @This();

pub const Proto = EventTarget;

_proto: *EventTarget,
_orientation: ?*Orientation = null,

pub fn asEventTarget(self: *Screen) *EventTarget {
    return self._proto;
}

pub fn getOrientation(self: *Screen, frame: *Frame) !*Orientation {
    if (self._orientation) |orientation| {
        return orientation;
    }
    const orientation = try Orientation.init(frame);
    self._orientation = orientation;
    return orientation;
}

pub fn getWidth(_: *const Screen, _: *Frame) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.screen_width)) |w| break :blk w;
        }
        break :blk display.screen_width;
    };
    return sdk_trace.tapU32("screen.width", v);
}

pub fn getHeight(_: *const Screen, _: *Frame) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.screen_height)) |h| break :blk h;
        }
        break :blk display.screen_height;
    };
    return sdk_trace.tapU32("screen.height", v);
}

pub fn getAvailWidth(self: *const Screen, frame: *Frame) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.avail_width)) |w| break :blk w;
        }
        break :blk self.getWidth(frame);
    };
    return sdk_trace.tapU32("screen.availWidth", v);
}

pub fn getAvailHeight(_: *const Screen) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.avail_height)) |h| break :blk h;
        }
        break :blk display.avail_height;
    };
    return sdk_trace.tapU32("screen.availHeight", v);
}

pub fn getColorDepth(_: *const Screen) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.color_depth)) |d| break :blk d;
        }
        break :blk 24;
    };
    return sdk_trace.tapU32("screen.colorDepth", v);
}

pub fn getAvailLeft(_: *const Screen) i32 {
    return 0;
}

pub fn getAvailTop(_: *const Screen) i32 {
    return 0;
}

pub fn getPixelDepth(_: *const Screen) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.pixel_depth)) |d| break :blk d;
        }
        break :blk 24;
    };
    return sdk_trace.tapU32("screen.pixelDepth", v);
}

pub fn getIsExtended(_: *const Screen) bool {
    return false;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Screen);

    pub const Meta = struct {
        pub const name = "Screen";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const width = bridge.accessor(Screen.getWidth, null, .{});
    pub const height = bridge.accessor(Screen.getHeight, null, .{});
    pub const availWidth = bridge.accessor(Screen.getAvailWidth, null, .{});
    pub const availHeight = bridge.accessor(Screen.getAvailHeight, null, .{});
    pub const colorDepth = bridge.accessor(Screen.getColorDepth, null, .{});
    pub const pixelDepth = bridge.accessor(Screen.getPixelDepth, null, .{});
    pub const availLeft = bridge.accessor(Screen.getAvailLeft, null, .{});
    pub const availTop = bridge.accessor(Screen.getAvailTop, null, .{});
    pub const isExtended = bridge.accessor(Screen.getIsExtended, null, .{});
    pub const orientation = bridge.accessor(Screen.getOrientation, null, .{});
};

pub const Orientation = struct {
    pub const Proto = EventTarget;

    _proto: *EventTarget,

    pub fn init(frame: *Frame) !*Orientation {
        return frame._factory.eventTarget(Orientation{
            ._proto = undefined,
        });
    }

    pub fn asEventTarget(self: *Orientation) *EventTarget {
        return self._proto;
    }

    pub fn getAngle(_: *const Orientation) i32 {
        if (fingerprint.get()) |snap| {
            if (snap.i32Val(.orientation_angle)) |a| return a;
        }
        return 0;
    }

    pub fn getType(_: *const Orientation) []const u8 {
        if (fingerprint.get()) |snap| {
            if (snap.str(.orientation_type)) |t| return t;
        }
        return "landscape-primary";
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Orientation);

        pub const Meta = struct {
            pub const name = "ScreenOrientation";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };

        pub const angle = bridge.accessor(Orientation.getAngle, null, .{});
        pub const @"type" = bridge.accessor(Orientation.getType, null, .{});
    };
};
