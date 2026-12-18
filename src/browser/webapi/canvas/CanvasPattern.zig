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

const js = @import("../../js/js.zig");

const Execution = js.Execution;

const std = @import("std");
const CanvasPattern = @This();
const Canvas = @import("../element/html/Canvas.zig");
const Image = @import("../element/html/Image.zig");
const Offscreen = @import("OffscreenCanvas.zig");
const identity = [6]f64{ 1, 0, 0, 1, 0, 0 };

_repetition: []const u8,
_pixels: []const u8 = "",
_width: u32 = 0,
_height: u32 = 0,
_matrix: [6]f64 = identity,

pub fn init(source: js.Value, repetition: []const u8, exec: *const Execution) !*CanvasPattern {
    const local = exec.js.local.?;
    const pixels = blk: {
        if (local.jsValueToZig(*Canvas, source)) |el| {
            break :blk el.rasterRgba();
        } else |_| {}
        if (local.jsValueToZig(*Offscreen, source)) |el| {
            break :blk if (el._context) |ctx| ctx._paint._canvas.rasterRgba() else null;
        } else |_| {}
        if (local.jsValueToZig(*Image, source)) |img| {
            break :blk img.decodedRgba(&exec.page.frame);
        } else |_| {}
        return error.TypeError;
    };
    var pattern = CanvasPattern{ ._repetition = try exec.arena.dupe(u8, repetition) };
    if (pixels) |p| {
        pattern._pixels = try exec.arena.dupe(u8, p.rgba);
        pattern._width = p.width;
        pattern._height = p.height;
    }
    return exec._factory.create(pattern);
}
pub fn setTransform(self: *CanvasPattern, opts: ?js.Value) !void {
    var m = identity;
    if (opts) |value| {
        if (!value.isObject()) return error.TypeError;
        const obj = value.toObject();
        for ([_][]const u8{ "a", "b", "c", "d", "e", "f" }, 0..) |key, i| {
            const v = try obj.get(key);
            if (!v.isUndefined()) m[i] = try v.toF64();
        }
    }
    self._matrix = m;
}
pub fn sample(self: *const CanvasPattern, x: f64, y: f64) [4]u8 {
    if (self._width == 0 or self._height == 0) return @splat(0);
    const m = self._matrix;
    const det = m[0] * m[3] - m[1] * m[2];
    if (det == 0) return @splat(0);
    const u = @floor((m[3] * (x - m[4]) - m[2] * (y - m[5])) / det);
    const v = @floor((m[0] * (y - m[5]) - m[1] * (x - m[4])) / det);
    if (!std.math.isFinite(u) or !std.math.isFinite(v)) return @splat(0);
    const w: f64 = @floatFromInt(self._width);
    const h: f64 = @floatFromInt(self._height);
    const rep = self._repetition;
    if ((u < 0 or u >= w) and (std.mem.eql(u8, rep, "no-repeat") or std.mem.eql(u8, rep, "repeat-y"))) return @splat(0);
    if ((v < 0 or v >= h) and (std.mem.eql(u8, rep, "no-repeat") or std.mem.eql(u8, rep, "repeat-x"))) return @splat(0);
    const i: usize = @intFromFloat(@mod(v, h) * w + @mod(u, w));
    return self._pixels[i * 4 ..][0..4].*;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(CanvasPattern);

    pub const Meta = struct {
        pub const name = "CanvasPattern";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const setTransform = bridge.function(CanvasPattern.setTransform, .{});
};
