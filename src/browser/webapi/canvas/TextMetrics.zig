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

const lp = @import("lightpanda");

const js = @import("../../js/js.zig");
const Page = @import("../../Page.zig");

const Execution = js.Execution;

/// Canvas and flow layout share font outlines and advance widths.
const TextMetrics = @This();

_rc: lp.RC = .{},
_width: f64,
_left: f64 = 0,
_right: ?f64 = null,
_ascent: f64,
_descent: f64,
_font_ascent: f64,
_font_descent: f64,

extern "c" fn lp_canvas_metrics(ptr: [*]const u8, len: usize, size: f64, out: *[7]f64) bool;

pub fn advance(text: []const u8, size: f64) ?f64 {
    var metrics: [7]f64 = undefined;
    if (!lp_canvas_metrics(text.ptr, text.len, size, &metrics)) return null;
    return metrics[0];
}

pub fn measured(text: []const u8, size: f64, exec: *const Execution) !*TextMetrics {
    var m: [7]f64 = undefined;
    if (!lp_canvas_metrics(text.ptr, text.len, size, &m)) return error.InvalidArgument;
    return exec._factory.create(TextMetrics{
        ._width = m[0],
        ._left = m[1],
        ._right = m[2],
        ._ascent = m[3],
        ._descent = m[4],
        ._font_ascent = m[5],
        ._font_descent = m[6],
    });
}
pub fn getLeft(self: *const TextMetrics) f64 {
    return self._left;
}
pub fn getRight(self: *const TextMetrics) f64 {
    return self._right orelse self._width;
}

pub fn init(width: f64, font_size: f64, exec: *const Execution) !*TextMetrics {
    // Chrome's empty string has no ink, so the actual box is 0. The font box
    // stays the face metrics: about 1.2em above the baseline and 0.3em below
    // for the default sans at 10px (12 and 3).
    const ink = width != 0;
    return exec._factory.create(TextMetrics{
        ._width = width,
        ._ascent = if (ink) font_size * 0.8 else 0,
        ._descent = if (ink) font_size * 0.2 else 0,
        ._font_ascent = font_size * 1.2,
        ._font_descent = font_size * 0.3,
    });
}

pub fn deinit(self: *TextMetrics, page: *Page) void {
    page.factory.destroy(self);
}

pub fn acquireRef(self: *TextMetrics) void {
    self._rc.acquire();
}

pub fn releaseRef(self: *TextMetrics, page: *Page) void {
    self._rc.release(self, page);
}

pub fn getWidth(self: *const TextMetrics) f64 {
    return self._width;
}

pub fn getAscent(self: *const TextMetrics) f64 {
    return self._ascent;
}

pub fn getDescent(self: *const TextMetrics) f64 {
    return self._descent;
}

pub fn getFontAscent(self: *const TextMetrics) f64 {
    return self._font_ascent;
}

pub fn getFontDescent(self: *const TextMetrics) f64 {
    return self._font_descent;
}

pub fn getIdeographicBaseline(self: *const TextMetrics) f64 {
    return -self._descent;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(TextMetrics);

    pub const Meta = struct {
        pub const name = "TextMetrics";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const width = bridge.accessor(TextMetrics.getWidth, null, .{});
    pub const actualBoundingBoxLeft = bridge.accessor(TextMetrics.getLeft, null, .{});
    pub const actualBoundingBoxRight = bridge.accessor(TextMetrics.getRight, null, .{});
    pub const actualBoundingBoxAscent = bridge.accessor(TextMetrics.getAscent, null, .{});
    pub const actualBoundingBoxDescent = bridge.accessor(TextMetrics.getDescent, null, .{});
    pub const fontBoundingBoxAscent = bridge.accessor(TextMetrics.getFontAscent, null, .{});
    pub const fontBoundingBoxDescent = bridge.accessor(TextMetrics.getFontDescent, null, .{});
    pub const emHeightAscent = bridge.accessor(TextMetrics.getFontAscent, null, .{});
    pub const emHeightDescent = bridge.accessor(TextMetrics.getFontDescent, null, .{});
    pub const hangingBaseline = bridge.accessor(TextMetrics.getAscent, null, .{});
    pub const alphabeticBaseline = bridge.property(0.0, .{ .template = false });
    pub const ideographicBaseline = bridge.accessor(TextMetrics.getIdeographicBaseline, null, .{});
};
