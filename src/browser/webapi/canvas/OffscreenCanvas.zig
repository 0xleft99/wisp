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
const js = @import("../../js/js.zig");
const fingerprint = @import("../../fingerprint.zig");

const Blob = @import("../Blob.zig");
const OffscreenCanvasRenderingContext2D = @import("OffscreenCanvasRenderingContext2D.zig");

const Execution = js.Execution;

/// https://developer.mozilla.org/en-US/docs/Web/API/OffscreenCanvas
const OffscreenCanvas = @This();

pub const _prototype_root = true;

_width: u32,
_height: u32,
_context: ?*OffscreenCanvasRenderingContext2D = null,

fn resize(self: *OffscreenCanvas) void {
    if (self._context) |ctx| {
        const bitmap = ctx._paint._canvas;
        bitmap.* = .{ ._offscreen_size = .{ self._width, self._height } };
        ctx._paint = .{ ._canvas = bitmap };
    }
}

/// Since there's no base class rendering contexts inherit from,
/// we're using tagged union.
const DrawingContext = union(enum) {
    @"2d": *OffscreenCanvasRenderingContext2D,
};

pub fn constructor(width: u32, height: u32, exec: *Execution) !*OffscreenCanvas {
    return exec._factory.create(OffscreenCanvas{
        ._width = width,
        ._height = height,
    });
}

pub fn getWidth(self: *const OffscreenCanvas) u32 {
    return self._width;
}

pub fn setWidth(self: *OffscreenCanvas, value: u32) void {
    self._width = value;
    self.resize();
}

pub fn getHeight(self: *const OffscreenCanvas) u32 {
    return self._height;
}

pub fn setHeight(self: *OffscreenCanvas, value: u32) void {
    self._height = value;
    self.resize();
}

pub fn getContext(self: *OffscreenCanvas, context_type: []const u8, exec: *Execution) !?DrawingContext {
    if (std.mem.eql(u8, context_type, "2d")) {
        if (self._context) |ctx| return .{ .@"2d" = ctx };
        const bitmap = try exec.arena.create(@import("../element/html/Canvas.zig"));
        bitmap.* = .{ ._offscreen_size = .{ self._width, self._height } };
        const ctx = try exec._factory.create(OffscreenCanvasRenderingContext2D{ ._paint = .{ ._canvas = bitmap }, ._owner = self });
        self._context = ctx;
        return .{ .@"2d" = ctx };
    }

    return null;
}

/// Serialize the current bitmap exactly once, including transparent pixels.
pub fn convertToBlob(self: *const OffscreenCanvas, exec: *Execution) !js.Promise {
    if (!BlankPNG.hasBitmap(self._width, self._height) or self._width > 4096 or self._height > 4096) {
        const resolver = exec.js.local.?.createPromiseResolver();
        resolver.reject("empty bitmap", @import("../DOMException.zig").init("No bitmap", "IndexSizeError"));
        return resolver.promise();
    }
    const png = blk: {
        if (self._context) |ctx| {
            if (ctx._paint._canvas.rasterRgba()) |pix| break :blk try @import("../../image_pixels.zig").encodePng(exec.call_arena, pix.rgba, pix.width, pix.height);
        }
        break :blk try @import("../../canvas_png.zig").blankPng(exec.call_arena, self._width, self._height);
    };
    return exec.js.local.?.resolvePromise(try Blob.initFromBytes(png, "image/png", exec));
}

/// Returns an ImageBitmap with the rendered content (stub).
pub fn transferToImageBitmap(_: *OffscreenCanvas) ?void {
    // ImageBitmap not implemented yet, return null
    return null;
}

pub const BlankPNG = struct {
    const mime = "image/png";

    const base64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

    pub const data_url = "data:" ++ mime ++ ";base64," ++ base64;

    pub const bytes = blk: {
        const decoder = std.base64.standard.Decoder;
        var buf: [decoder.calcSizeForSlice(base64) catch unreachable]u8 = undefined;
        decoder.decode(&buf, base64) catch unreachable;
        break :blk buf;
    };

    /// Largest canvas Chrome backs with a bitmap (16384 x 16384). Past that, and
    /// at zero size, there are no pixels to serialize and the serializers answer
    /// with the spec's "no data" values.
    const max_area = 16384 * 16384;

    pub fn hasBitmap(width: u32, height: u32) bool {
        return width > 0 and height > 0 and @as(u64, width) * height <= max_area;
    }

    pub fn blob(exec: *js.Execution) !*Blob {
        return Blob.initFromBytes(&BlankPNG.bytes, BlankPNG.mime, exec);
    }
};

pub const JsApi = struct {
    pub const bridge = js.Bridge(OffscreenCanvas);

    pub const Meta = struct {
        pub const name = "OffscreenCanvas";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(OffscreenCanvas.constructor, .{});
    pub const width = bridge.accessor(OffscreenCanvas.getWidth, OffscreenCanvas.setWidth, .{});
    pub const height = bridge.accessor(OffscreenCanvas.getHeight, OffscreenCanvas.setHeight, .{});
    pub const getContext = bridge.function(OffscreenCanvas.getContext, .{});
    pub const convertToBlob = bridge.function(OffscreenCanvas.convertToBlob, .{});
    pub const transferToImageBitmap = bridge.function(OffscreenCanvas.transferToImageBitmap, .{});
};

const testing = @import("../../../testing.zig");
test "WebApi: OffscreenCanvas" {
    try testing.htmlRunner("canvas/offscreen_canvas.html", .{});
}
