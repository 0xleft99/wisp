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

const std = @import("std");

const js = @import("../../js/js.zig");

const Canvas = @import("../element/html/Canvas.zig");
const Image = @import("../element/html/Image.zig");
const ImageData = @import("../ImageData.zig");
const context2d = @import("context2d.zig");
const image_pixels = @import("../../image_pixels.zig");
const text_measure = @import("../../text_measure.zig");
const TextMetrics = @import("TextMetrics.zig");
const CanvasGradient = @import("CanvasGradient.zig");
const CanvasPattern = @import("CanvasPattern.zig");

const Execution = js.Execution;

/// This class doesn't implement a `constructor`.
/// It can be obtained with a call to `HTMLCanvasElement#getContext`.
/// https://developer.mozilla.org/en-US/docs/Web/API/CanvasRenderingContext2D
const CanvasRenderingContext2D = @This();
/// Reference to the parent canvas element.
/// https://developer.mozilla.org/en-US/docs/Web/API/CanvasRenderingContext2D/canvas
_canvas: *Canvas,
_state: context2d.State = .{},
// Current transform, column form: x' = a*x + c*y + e, y' = b*x + d*y + f.
_m: [6]f64 = .{ 1, 0, 0, 1, 0, 0 },
_saved: [16]Saved = undefined,
_saved_len: u8 = 0,
// Path verbs in device pixels. The current path is not part of save/restore.
_verbs: [256]Verb = undefined,
_verb_len: u16 = 0,
_has_pen: bool = false,
_ux: f64 = 0,
_uy: f64 = 0,
_subx: f64 = 0,
_suby: f64 = 0,
_clip: ?[]const u8 = null,
_masks: [17]?[]u8 = @splat(null),

const Saved = struct {
    state: context2d.State,
    m: [6]f64,
    clip_mask: ?[]const u8,
};

/// Matches `LpPathVerb` in the raster crate. kind: 0 move, 1 line, 2 quad, 3 cubic, 4 close.
const Verb = extern struct {
    kind: u8,
    x: f32 = 0,
    y: f32 = 0,
    c1x: f32 = 0,
    c1y: f32 = 0,
    c2x: f32 = 0,
    c2y: f32 = 0,
};

extern "c" fn lp_canvas_paint(
    ops: [*]const Verb,
    ops_len: usize,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    stroke: u8,
    line_width: f32,
    evenodd: u8,
    width: u32,
    height: u32,
    pixels: [*]u8,
) i32;

pub fn getCanvas(self: *const CanvasRenderingContext2D) *Canvas {
    return self._canvas;
}

pub fn getFillStyle(self: *const CanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._state.getStyle(.fill, exec);
}

pub fn setFillStyle(self: *CanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._state.setStyle(.fill, value);
}

pub fn getStrokeStyle(self: *const CanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._state.getStyle(.stroke, exec);
}

pub fn setStrokeStyle(self: *CanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._state.setStyle(.stroke, value);
}

const WidthOrImageData = union(enum) {
    width: u32,
    image_data: *ImageData,
};

pub fn createImageData(
    _: *const CanvasRenderingContext2D,
    width_or_image_data: WidthOrImageData,
    /// If `ImageData` variant preferred, this is null.
    maybe_height: ?u32,
    /// Can be used if width and height provided.
    maybe_settings: ?ImageData.ConstructorSettings,
    exec: *Execution,
) !*ImageData {
    switch (width_or_image_data) {
        .width => |width| {
            const height = maybe_height orelse return error.TypeError;
            return ImageData.init(width, height, maybe_settings, exec);
        },
        .image_data => |image_data| {
            return ImageData.init(image_data._width, image_data._height, null, exec);
        },
    }
}

pub fn putImageData(self: *CanvasRenderingContext2D, image_data: *ImageData, dx: f64, dy: f64, _: ?f64, _: ?f64, _: ?f64, _: ?f64, exec: *Execution) void {
    self.noteDraw(0x32, "", dx, dy);
    const local = exec.js.local orelse return;
    const src = image_data._data.local(local).slice();
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    image_pixels.putRgba(
        pixels,
        self._canvas._pixel_w,
        self._canvas._pixel_h,
        src,
        image_data._width,
        image_data._height,
        @intFromFloat(@floor(dx)),
        @intFromFloat(@floor(dy)),
    );
    self._canvas._has_raster = true;
}

const ImageSource = union(enum) {
    image: *Image,
    canvas: *Canvas,
};

pub fn drawImage(
    self: *CanvasRenderingContext2D,
    source: ImageSource,
    a: f64,
    b: f64,
    c: ?f64,
    d: ?f64,
    e: ?f64,
    f: ?f64,
    g: ?f64,
    h: ?f64,
    exec: *Execution,
) void {
    self.noteDraw(0x31, "", a + (c orelse 0), b + (d orelse 0));
    const src_pix: ?image_pixels.View = switch (source) {
        .image => |img| img.decodedRgba(&exec.page.frame),
        .canvas => |other| other.rasterRgba(),
    };
    const pix = src_pix orelse return;

    var sx: u32 = 0;
    var sy: u32 = 0;
    var sw: u32 = pix.width;
    var sh: u32 = pix.height;
    var dx: f64 = a;
    var dy: f64 = b;
    var dw: f64 = @floatFromInt(pix.width);
    var dh: f64 = @floatFromInt(pix.height);
    if (e != null) {
        sx = @intFromFloat(@max(0, @floor(a)));
        sy = @intFromFloat(@max(0, @floor(b)));
        sw = @intFromFloat(@max(0, @floor(c orelse 0)));
        sh = @intFromFloat(@max(0, @floor(d orelse 0)));
        dx = e.?;
        dy = f orelse 0;
        dw = g orelse dw;
        dh = h orelse dh;
    } else if (c != null) {
        dw = c.?;
        dh = d orelse dh;
    }
    if (sw == 0 or sh == 0 or dw <= 0 or dh <= 0) return;

    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const prior = self.beginDraw(pixels, exec) catch return;
    defer self.endDraw(pixels, prior);
    image_pixels.blit(
        pixels,
        self._canvas._pixel_w,
        self._canvas._pixel_h,
        pix.rgba,
        pix.width,
        pix.height,
        @intFromFloat(@floor(dx)),
        @intFromFloat(@floor(dy)),
        @intFromFloat(@floor(dw)),
        @intFromFloat(@floor(dh)),
        sx,
        sy,
        sw,
        sh,
    );
    self._canvas._has_raster = true;
}

pub fn getImageData(
    self: *const CanvasRenderingContext2D,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    exec: *Execution,
) !*ImageData {
    if (sw == 0 or sh == 0 or @abs(sw) > 4096 or @abs(sh) > 4096) return error.IndexSizeError;
    const image_data = try ImageData.init(@abs(sw), @abs(sh), null, exec);
    if (self._canvas.rasterRgba()) |pix| {
        const left = sx +| @min(sw, 0);
        const top = sy +| @min(sh, 0);
        copyRasterRect(image_data, pix.rgba, pix.width, pix.height, left, top, exec);
    }
    return image_data;
}

fn copyRasterRect(image_data: *ImageData, src: []const u8, cw: u32, ch: u32, sx: i32, sy: i32, exec: *Execution) void {
    const local = exec.js.local orelse return;
    const dst = image_data._data.local(local).slice();
    const dw = image_data._width;
    const dh = image_data._height;
    var y: u32 = 0;
    while (y < dh) : (y += 1) {
        const syi = sy +| @as(i32, @intCast(y));
        if (syi < 0 or syi >= ch) continue;
        var x: u32 = 0;
        while (x < dw) : (x += 1) {
            const sxi = sx +| @as(i32, @intCast(x));
            if (sxi < 0 or sxi >= cw) continue;
            const di = (@as(usize, y) * dw + x) * 4;
            const si = (@as(usize, @intCast(syi)) * cw + @as(usize, @intCast(sxi))) * 4;
            if (di + 4 > dst.len or si + 4 > src.len) continue;
            @memcpy(dst[di..][0..4], src[si..][0..4]);
        }
    }
}

fn tapRect(comptime api: []const u8, x: f64, y: f64, w: f64, h: f64) void {
    var buf: [48]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d},{d},{d},{d}", .{
        @as(i32, @intFromFloat(@floor(x))),
        @as(i32, @intFromFloat(@floor(y))),
        @as(i32, @intFromFloat(@floor(w))),
        @as(i32, @intFromFloat(@floor(h))),
    }) catch "rect";
    @import("../../sdk_trace.zig").tapCall(api, "", detail);
}

fn tapText(comptime api: []const u8, self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64) void {
    var buf: [96]u8 = undefined;
    var hex: [32]u8 = undefined;
    // A 16-byte dump is 32 hex digits. `n * 2` narrowed into a 5-bit index
    // (max 31) and aborted the process on the 16th byte.
    const n: usize = @min(text.len, 16);
    const digits = "0123456789abcdef";
    var hex_len: usize = 0;
    var i: usize = 0;
    while (i < n) : (i += 1) {
        const c = text[i];
        hex[hex_len] = digits[c >> 4];
        hex_len += 1;
        hex[hex_len] = digits[c & 0x0f];
        hex_len += 1;
    }
    const rgba = self.ink();
    const detail = std.fmt.bufPrint(&buf, "{s} {d} {d} {d} {d} {d},{d}", .{
        hex[0..hex_len],
        rgba[0],
        rgba[1],
        rgba[2],
        rgba[3],
        finiteI32(x),
        finiteI32(y),
    }) catch "text";
    @import("../../sdk_trace.zig").tapCall(api, "", detail);
}

fn finiteI32(v: f64) i32 {
    if (!std.math.isFinite(v)) return 0;
    const f = @floor(v);
    if (f >= @as(f64, @floatFromInt(std.math.maxInt(i32)))) return std.math.maxInt(i32);
    if (f <= @as(f64, @floatFromInt(std.math.minInt(i32)))) return std.math.minInt(i32);
    return @intFromFloat(f);
}

fn noteDraw(self: *CanvasRenderingContext2D, tag: u64, text: []const u8, a: f64, b: f64) void {
    var h = self._canvas._draw_hash ^ tag ^ @as(u64, @bitCast(a)) ^ @as(u64, @bitCast(b));
    for (text) |c| {
        h = h *% 131 +% c;
    }
    self._canvas._draw_hash = if (h == 0) 1 else h;
}

pub fn getFont(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.font();
}

pub fn setFont(self: *CanvasRenderingContext2D, value: []const u8, exec: *const Execution) !void {
    @import("../../sdk_trace.zig").tapCall("canvas.font", "", value[0..@min(value.len, 40)]);
    return self._state.setFont(value, exec);
}

pub fn measureText(self: *const CanvasRenderingContext2D, text: []const u8, exec: *const Execution) !*TextMetrics {
    var buf: [24]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "n={d}", .{text.len}) catch "m";
    @import("../../sdk_trace.zig").tapCall("canvas.measureText", "", detail);
    return self._state.measureText(text, exec);
}

pub fn setLineDash(self: *CanvasRenderingContext2D, segments: []const f64, exec: *const Execution) !void {
    return self._state.setLineDash(segments, exec);
}

pub fn getLineDash(self: *const CanvasRenderingContext2D) []const f64 {
    return self._state.lineDash();
}

pub fn roundRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, radii: ?js.Value) !void {
    if (!finite6(x, y, w, h, 0, 0)) return;
    var r: [4]f64 = @splat(0);
    if (radii) |value| {
        if (value.isArray()) {
            const list = try value.local.jsValueToZig([]const f64, value);
            if (list.len == 0 or list.len > 4) return error.RangeError;
            r[0] = list[0];
            r[1] = if (list.len > 1) list[1] else r[0];
            r[2] = if (list.len > 2) list[2] else r[0];
            r[3] = if (list.len > 3) list[3] else r[1];
        } else r = @splat(try value.local.jsValueToZig(f64, value));
    }
    for (r) |v| {
        if (!std.math.isFinite(v)) return;
        if (v < 0) return error.RangeError;
    }
    if (w < 0) {
        std.mem.swap(f64, &r[0], &r[1]);
        std.mem.swap(f64, &r[3], &r[2]);
    }
    if (h < 0) {
        std.mem.swap(f64, &r[0], &r[3]);
        std.mem.swap(f64, &r[1], &r[2]);
    }
    var scale_factor: f64 = 1;
    for (0..4) |i| {
        const sum = r[i] + r[(i + 1) % 4];
        if (sum > 0) scale_factor = @min(scale_factor, (if (i % 2 == 0) @abs(w) else @abs(h)) / sum);
    }
    for (&r) |*v| v.* *= scale_factor;
    const left = @min(x, x + w);
    const top = @min(y, y + h);
    const right = @max(x, x + w);
    const bottom = @max(y, y + h);
    self.moveTo(left + r[0], top);
    self.lineTo(right - r[1], top);
    self.quadraticCurveTo(right, top, right, top + r[1]);
    self.lineTo(right, bottom - r[2]);
    self.quadraticCurveTo(right, bottom, right - r[2], bottom);
    self.lineTo(left + r[3], bottom);
    self.quadraticCurveTo(left, bottom, left, bottom - r[3]);
    self.lineTo(left, top + r[0]);
    self.quadraticCurveTo(left, top, left + r[0], top);
    self.closePath();
}
pub fn ellipse(self: *CanvasRenderingContext2D, x: f64, y: f64, rx: f64, ry: f64, rotation: f64, start: f64, end: f64, ccw: ?bool) !void {
    if (!finite6(x, y, rx, ry, rotation, start) or !std.math.isFinite(end)) return;
    if (rx < 0 or ry < 0) return error.IndexSizeError;
    const sweep = arcSweep(start, end, ccw orelse false);
    if (!std.math.isFinite(sweep)) return;
    const steps: u32 = @intFromFloat(@max(1, @min(64, @ceil(@abs(sweep) * 10))));
    const cos = @cos(rotation);
    const sin = @sin(rotation);
    for (0..steps + 1) |i| {
        const angle = start + sweep * @as(f64, @floatFromInt(i)) / @as(f64, @floatFromInt(steps));
        const ux = rx * @cos(angle);
        const uy = ry * @sin(angle);
        const px = x + ux * cos - uy * sin;
        const py = y + ux * sin + uy * cos;
        if (self._has_pen) self.lineTo(px, py) else self.moveTo(px, py);
    }
}
// Query the exact same transformed curves and stroke width as painting.
// A small, translated tile avoids rasterizing an entire canvas per query.
fn hit(self: *const CanvasRenderingContext2D, x: f64, y: f64, stroke_mode: bool, evenodd: bool) bool {
    if (!std.math.isFinite(x) or !std.math.isFinite(y) or self._verb_len == 0) return false;
    var ops: [256]Verb = undefined;
    const ox: f32 = @floatCast(x);
    const oy: f32 = @floatCast(y);
    for (self._verbs[0..self._verb_len], 0..) |v, i| {
        ops[i] = .{ .kind = v.kind, .x = (v.x - ox) * 8 + 1.5, .y = (v.y - oy) * 8 + 1.5, .c1x = (v.c1x - ox) * 8 + 1.5, .c1y = (v.c1y - oy) * 8 + 1.5, .c2x = (v.c2x - ox) * 8 + 1.5, .c2y = (v.c2y - oy) * 8 + 1.5 };
    }
    var pixels: [36]u8 = @splat(0);
    _ = lp_canvas_paint(&ops, self._verb_len, 255, 255, 255, 255, @intFromBool(stroke_mode), self.deviceLineWidth() * 8, @intFromBool(evenodd), 3, 3, &pixels);
    return pixels[19] >= 128;
}
pub fn isPointInPath(self: *const CanvasRenderingContext2D, x: f64, y: f64, rule: ?[]const u8) bool {
    return self.hit(x, y, false, std.mem.eql(u8, rule orelse "nonzero", "evenodd"));
}
pub fn isPointInStroke(self: *const CanvasRenderingContext2D, x: f64, y: f64) bool {
    return self.hit(x, y, true, false);
}

pub fn createLinearGradient(_: *const CanvasRenderingContext2D, x: f64, y: f64, a: f64, b: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(.linear, .{ x, y, a, b, 0, 0 }, exec);
}
pub fn createRadialGradient(_: *const CanvasRenderingContext2D, x: f64, y: f64, r: f64, a: f64, b: f64, s: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(.radial, .{ x, y, r, a, b, s }, exec);
}
pub fn createConicGradient(_: *const CanvasRenderingContext2D, angle: f64, x: f64, y: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(.conic, .{ x, y, angle, 0, 0, 0 }, exec);
}
pub fn createPattern(_: *const CanvasRenderingContext2D, source: js.Value, repetition_: ?[]const u8, exec: *const Execution) !*CanvasPattern {
    const repetition = repetition_ orelse "repeat";
    const known = [_][]const u8{ "", "repeat", "repeat-x", "repeat-y", "no-repeat" };
    for (known) |k| {
        if (std.mem.eql(u8, repetition, k)) return CanvasPattern.init(source, k, exec);
    }
    return error.SyntaxError;
}

pub fn save(self: *CanvasRenderingContext2D) void {
    if (self._saved_len >= self._saved.len) return;
    self._saved[self._saved_len] = .{ .state = self._state, .m = self._m, .clip_mask = self._clip };
    self._saved_len += 1;
}
pub fn restore(self: *CanvasRenderingContext2D) void {
    if (self._saved_len == 0) return;
    self._saved_len -= 1;
    const saved = self._saved[self._saved_len];
    self._state = saved.state;
    self._m = saved.m;
    self._clip = saved.clip_mask;
}
pub fn scale(self: *CanvasRenderingContext2D, x: f64, y: f64) void {
    self.transform(x, 0, 0, y, 0, 0);
}
pub fn rotate(self: *CanvasRenderingContext2D, angle: f64) void {
    if (!std.math.isFinite(angle)) return;
    const c = @cos(angle);
    const s = @sin(angle);
    self.transform(c, s, -s, c, 0, 0);
}
pub fn translate(self: *CanvasRenderingContext2D, x: f64, y: f64) void {
    self.transform(1, 0, 0, 1, x, y);
}
pub fn transform(self: *CanvasRenderingContext2D, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) void {
    if (!finite6(a, b, c, d, e, f)) return;
    const m = self._m;
    self._m = .{
        m[0] * a + m[2] * b,
        m[1] * a + m[3] * b,
        m[0] * c + m[2] * d,
        m[1] * c + m[3] * d,
        m[0] * e + m[2] * f + m[4],
        m[1] * e + m[3] * f + m[5],
    };
}
pub fn setTransform(self: *CanvasRenderingContext2D, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) void {
    if (!finite6(a, b, c, d, e, f)) return;
    self._m = .{ a, b, c, d, e, f };
}
pub fn resetTransform(self: *CanvasRenderingContext2D) void {
    self._m = .{ 1, 0, 0, 1, 0, 0 };
}
pub fn clearRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    if (!finite6(x, y, w, h, 0, 0) or w == 0 or h == 0) return;
    const pixels = self._canvas._pixels orelse return;
    const width = self._canvas._pixel_w;
    const height = self._canvas._pixel_h;
    const m = self._m;
    const det = m[0] * m[3] - m[1] * m[2];
    if (det == 0 or !std.math.isFinite(det)) return;
    const sx = @min(x, x + w);
    const ex = @max(x, x + w);
    const sy = @min(y, y + h);
    const ey = @max(y, y + h);
    if (self.matrixIsIdentity() and self._clip == null and sx <= 0 and sy <= 0 and ex >= @as(f64, @floatFromInt(width)) and ey >= @as(f64, @floatFromInt(height))) {
        @memset(pixels, 0);
        return;
    }
    const prior = self.beginDraw(pixels, exec) catch return;
    defer self.endDraw(pixels, prior);
    for (0..height) |iy| {
        const py = @as(f64, @floatFromInt(iy)) + 0.5 - m[5];
        for (0..width) |ix| {
            const px = @as(f64, @floatFromInt(ix)) + 0.5 - m[4];
            const u = (m[3] * px - m[2] * py) / det;
            const v = (m[0] * py - m[1] * px) / det;
            if (u >= sx and u < ex and v >= sy and v < ey) @memset(pixels[(iy * width + ix) * 4 ..][0..4], 0);
        }
    }
}
pub fn fillRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    self.noteDraw(0x22, "", x + w, y + h);
    self.paintMappedRect(x, y, w, h, false, exec);
}
pub fn strokeRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    self.noteDraw(0x23, "", x + w, y + h);
    tapRect("canvas.strokeRect", x, y, w, h);
    self.paintMappedRect(x, y, w, h, true, exec);
}
pub fn beginPath(self: *CanvasRenderingContext2D) void {
    self._verb_len = 0;
    self._has_pen = false;
}
pub fn closePath(self: *CanvasRenderingContext2D) void {
    if (!self._has_pen) return;
    self.pushVerb(.{ .kind = 4 });
    self._ux = self._subx;
    self._uy = self._suby;
}
pub fn moveTo(self: *CanvasRenderingContext2D, x: f64, y: f64) void {
    if (!std.math.isFinite(x) or !std.math.isFinite(y)) return;
    const p = self.map(x, y);
    self.pushVerb(.{ .kind = 0, .x = p.x, .y = p.y });
    self._ux = x;
    self._uy = y;
    self._subx = x;
    self._suby = y;
    self._has_pen = true;
}
pub fn lineTo(self: *CanvasRenderingContext2D, x: f64, y: f64) void {
    if (!self._has_pen or !std.math.isFinite(x) or !std.math.isFinite(y)) return;
    const p = self.map(x, y);
    self.pushVerb(.{ .kind = 1, .x = p.x, .y = p.y });
    self._ux = x;
    self._uy = y;
}
pub fn quadraticCurveTo(self: *CanvasRenderingContext2D, cpx: f64, cpy: f64, x: f64, y: f64) void {
    if (!self._has_pen or !finite6(cpx, cpy, x, y, 0, 0)) return;
    const c = self.map(cpx, cpy);
    const p = self.map(x, y);
    self.pushVerb(.{ .kind = 2, .x = p.x, .y = p.y, .c1x = c.x, .c1y = c.y });
    self._ux = x;
    self._uy = y;
}
pub fn bezierCurveTo(self: *CanvasRenderingContext2D, cp1x: f64, cp1y: f64, cp2x: f64, cp2y: f64, x: f64, y: f64) void {
    if (!self._has_pen or !finite6(cp1x, cp1y, cp2x, cp2y, x, y)) return;
    const c1 = self.map(cp1x, cp1y);
    const c2 = self.map(cp2x, cp2y);
    const p = self.map(x, y);
    self.pushVerb(.{ .kind = 3, .x = p.x, .y = p.y, .c1x = c1.x, .c1y = c1.y, .c2x = c2.x, .c2y = c2.y });
    self._ux = x;
    self._uy = y;
}
pub fn arc(self: *CanvasRenderingContext2D, x: f64, y: f64, radius: f64, start_angle: f64, end_angle: f64, counterclockwise_: ?bool) void {
    if (!(radius >= 0) or !std.math.isFinite(radius) or !std.math.isFinite(x) or !std.math.isFinite(y)) return;
    if (!std.math.isFinite(start_angle) or !std.math.isFinite(end_angle)) return;
    const ccw = counterclockwise_ orelse false;
    const sweep = arcSweep(start_angle, end_angle, ccw);
    const tau = std.math.tau;
    const steps: u32 = if (sweep == 0) 1 else @max(2, @min(24, @as(u32, @intFromFloat(@ceil(@abs(sweep) / tau * 24.0)))));
    var i: u32 = 0;
    while (i <= steps) : (i += 1) {
        const t = if (steps == 0) 0 else @as(f64, @floatFromInt(i)) / @as(f64, @floatFromInt(steps));
        const ang = start_angle + sweep * t;
        const px = x + @cos(ang) * radius;
        const py = y + @sin(ang) * radius;
        if (i == 0) {
            if (self._has_pen) self.lineTo(px, py) else self.moveTo(px, py);
        } else {
            self.lineTo(px, py);
        }
    }
}
pub fn arcTo(self: *CanvasRenderingContext2D, x1: f64, y1: f64, x2: f64, y2: f64, radius: f64) void {
    if (!finite6(x1, y1, x2, y2, radius, 0)) return;
    if (!self._has_pen) {
        self.moveTo(x1, y1);
        return;
    }
    if (!(radius > 0)) {
        self.lineTo(x1, y1);
        return;
    }
    var v1x = self._ux - x1;
    var v1y = self._uy - y1;
    var v2x = x2 - x1;
    var v2y = y2 - y1;
    const l1 = @sqrt(v1x * v1x + v1y * v1y);
    const l2 = @sqrt(v2x * v2x + v2y * v2y);
    if (!(l1 > 0) or !(l2 > 0)) {
        self.lineTo(x1, y1);
        return;
    }
    v1x /= l1;
    v1y /= l1;
    v2x /= l2;
    v2y /= l2;
    var dot = v1x * v2x + v1y * v2y;
    if (dot > 1) dot = 1;
    if (dot < -1) dot = -1;
    if (dot > 0.9999) {
        self.lineTo(x1, y1);
        return;
    }
    const theta = std.math.acos(dot);
    const half = theta * 0.5;
    const tan_half = @tan(half);
    if (!(tan_half > 0)) {
        self.lineTo(x1, y1);
        return;
    }
    const dist = @min(radius / tan_half, @min(l1, l2));
    const sx = x1 + v1x * dist;
    const sy = y1 + v1y * dist;
    const ex = x1 + v2x * dist;
    const ey = y1 + v2y * dist;
    var bx = v1x + v2x;
    var by = v1y + v2y;
    const bl = @sqrt(bx * bx + by * by);
    if (!(bl > 0)) {
        self.lineTo(x1, y1);
        return;
    }
    bx /= bl;
    by /= bl;
    const use_r = dist * tan_half;
    const sin_half = @sin(half);
    if (!(sin_half > 0)) {
        self.lineTo(sx, sy);
        return;
    }
    const cx = x1 + bx * (use_r / sin_half);
    const cy = y1 + by * (use_r / sin_half);
    const a0 = std.math.atan2(sy - cy, sx - cx);
    const a1 = std.math.atan2(ey - cy, ex - cx);
    const cross = v1x * v2y - v1y * v2x;
    self.lineTo(sx, sy);
    self.arc(cx, cy, use_r, a0, a1, cross > 0);
}
pub fn rect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64) void {
    if (!finite6(x, y, w, h, 0, 0)) return;
    self.moveTo(x, y);
    self.lineTo(x + w, y);
    self.lineTo(x + w, y + h);
    self.lineTo(x, y + h);
    self.closePath();
}
pub fn fill(self: *CanvasRenderingContext2D, rule: ?[]const u8, exec: *Execution) void {
    const evenodd = if (rule) |name| std.mem.eql(u8, name, "evenodd") else false;
    self.paintOps(self._verbs[0..self._verb_len], false, evenodd, exec);
}
pub fn stroke(self: *CanvasRenderingContext2D, exec: *Execution) void {
    @import("../../sdk_trace.zig").tapCall("canvas.stroke", "", "1");
    self.paintOps(self._verbs[0..self._verb_len], true, false, exec);
}
// Save/restore shares immutable masks. Draws without a clip take the fast
// path; clipped operations reuse a temporary from the call arena.
fn beginDraw(self: *CanvasRenderingContext2D, pixels: []u8, exec: *Execution) !?[]u8 {
    const mask = self._clip orelse return null;
    if (mask.len != pixels.len / 4) return error.InvalidImageSize;
    return try exec.call_arena.dupe(u8, pixels);
}

fn endDraw(self: *CanvasRenderingContext2D, pixels: []u8, prior: ?[]const u8) void {
    const saved = prior orelse return;
    const mask = self._clip orelse return;
    for (mask, 0..) |a, i| {
        if (a == 255) continue;
        const alpha: u32 = a;
        for (0..4) |channel| {
            const ix = i * 4 + channel;
            pixels[ix] = @intCast((@as(u32, pixels[ix]) * alpha + @as(u32, saved[ix]) * (255 - alpha) + 127) / 255);
        }
    }
}

pub fn clip(self: *CanvasRenderingContext2D, rule: ?[]const u8, exec: *Execution) !void {
    const pixels = try self._canvas.ensureRaster(exec.page.frame_arena);
    const temp = try exec.call_arena.alloc(u8, pixels.len);
    @memset(temp, 0);
    const even = std.mem.eql(u8, rule orelse "nonzero", "evenodd");
    if (self._verb_len > 0) _ = lp_canvas_paint(&self._verbs, self._verb_len, 255, 255, 255, 255, 0, 0, @intFromBool(even), self._canvas.getWidth(), self._canvas.getHeight(), temp.ptr);
    const n = pixels.len / 4;
    const slot = &self._masks[self._saved_len];
    if (slot.* == null or slot.*.?.len != n) slot.* = try exec.page.frame_arena.alloc(u8, n);
    const mask = slot.*.?;
    for (mask, 0..) |*a, i| {
        const old: u16 = if (self._clip) |previous| previous[i] else 255;
        a.* = @intCast((old * @as(u16, temp[i * 4 + 3]) + 127) / 255);
    }
    self._clip = mask;
}

const TextOptions = extern struct {
    transform: [6]f64,
    x: f64,
    y: f64,
    font_size: f64,
    max_width: f64,
    line_width: f64,
    width: u32,
    height: u32,
    color: [4]u8,
    alignment: u8,
    baseline: u8,
};
extern "c" fn lp_canvas_text(options: *const TextOptions, ptr: [*]const u8, len: usize, dst: [*]u8) bool;

fn paintText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, max_width: ?f64, outline: bool, exec: *Execution) void {
    if (text.len == 0 or !std.math.isFinite(x) or !std.math.isFinite(y)) return;
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const prior = self.beginDraw(pixels, exec) catch return;
    defer self.endDraw(pixels, prior);
    const opts = TextOptions{
        .transform = self._m,
        .x = x,
        .y = y,
        .font_size = self._state.font_size,
        .max_width = max_width orelse std.math.inf(f64),
        .line_width = if (outline) self._state.line_width else 0,
        .width = self._canvas.getWidth(),
        .height = self._canvas.getHeight(),
        .color = if (outline) self.strokeInk() else self.ink(),
        .alignment = switch (self._state.text_align) {
            .center => 1,
            .right, .end => 2,
            else => 0,
        },
        .baseline = switch (self._state.text_baseline) {
            .top, .hanging => 1,
            .middle => 2,
            .bottom, .ideographic => 3,
            else => 0,
        },
    };
    const style = if (outline) self._state.stroke_style else self._state.fill_style;
    const target = if (style == .color) pixels else exec.call_arena.alloc(u8, pixels.len) catch return;
    if (style != .color) @memset(target, 0);
    if (lp_canvas_text(&opts, text.ptr, text.len, target.ptr)) {
        if (style != .color) self.colorLayer(style, target, pixels);
        self._canvas._has_raster = true;
    }
}
pub fn fillText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, max_width: ?f64, exec: *Execution) void {
    self.paintText(text, x, y, max_width, false, exec);
}
pub fn strokeText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, max_width: ?f64, exec: *Execution) void {
    self.paintText(text, x, y, max_width, true, exec);
}

fn pushVerb(self: *CanvasRenderingContext2D, verb: Verb) void {
    if (self._verb_len >= self._verbs.len) return;
    self._verbs[self._verb_len] = verb;
    self._verb_len += 1;
}

fn map(self: *const CanvasRenderingContext2D, x: f64, y: f64) struct { x: f32, y: f32 } {
    const m = self._m;
    return .{
        .x = @floatCast(m[0] * x + m[2] * y + m[4]),
        .y = @floatCast(m[1] * x + m[3] * y + m[5]),
    };
}

fn matrixIsIdentity(self: *const CanvasRenderingContext2D) bool {
    const m = self._m;
    return m[0] == 1 and m[1] == 0 and m[2] == 0 and m[3] == 1 and m[4] == 0 and m[5] == 0;
}

fn deviceLineWidth(self: *const CanvasRenderingContext2D) f32 {
    const m = self._m;
    const sx = @sqrt(m[0] * m[0] + m[1] * m[1]);
    const sy = @sqrt(m[2] * m[2] + m[3] * m[3]);
    const w = self._state.line_width * (sx + sy) * 0.5;
    if (!(w > 0) or !std.math.isFinite(w)) return 0;
    return @floatCast(w);
}

fn paintMappedRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, is_stroke: bool, exec: *Execution) void {
    if (!finite6(x, y, w, h, 0, 0) or w == 0 or h == 0) return;
    var verbs: [5]Verb = undefined;
    const p0 = self.map(x, y);
    const p1 = self.map(x + w, y);
    const p2 = self.map(x + w, y + h);
    const p3 = self.map(x, y + h);
    verbs[0] = .{ .kind = 0, .x = p0.x, .y = p0.y };
    verbs[1] = .{ .kind = 1, .x = p1.x, .y = p1.y };
    verbs[2] = .{ .kind = 1, .x = p2.x, .y = p2.y };
    verbs[3] = .{ .kind = 1, .x = p3.x, .y = p3.y };
    verbs[4] = .{ .kind = 4 };
    self.paintOps(&verbs, is_stroke, false, exec);
}

fn colorLayer(self: *CanvasRenderingContext2D, style: context2d.Style, coverage: []const u8, pixels: []u8) void {
    const w = self._canvas.getWidth();
    const m = self._m;
    const det = m[0] * m[3] - m[1] * m[2];
    if (det == 0 or !std.math.isFinite(det)) return;
    var i: usize = 0;
    while (i < pixels.len) : (i += 4) {
        if (coverage[i + 3] == 0) continue;
        const dx = @as(f64, @floatFromInt(i / 4 % w)) + 0.5 - m[4];
        const dy = @as(f64, @floatFromInt(i / 4 / w)) + 0.5 - m[5];
        const x = (dx * m[3] - dy * m[2]) / det;
        const y = (dy * m[0] - dx * m[1]) / det;
        const color = switch (style) {
            .gradient => |g| g.sample(x, y),
            .pattern => |p| p.sample(x, y),
            .color => unreachable,
        };
        const alpha: u32 = (@as(u32, coverage[i + 3]) * color[3] + 127) / 255;
        if (alpha == 0) continue;
        const dst: u32 = @as(u32, pixels[i + 3]) * (255 - alpha);
        const out = alpha * 255 + dst;
        for (0..3) |k| pixels[i + k] = @intCast((alpha * 255 * color[k] + dst * pixels[i + k] + out / 2) / out);
        pixels[i + 3] = @intCast((out + 127) / 255);
    }
}

fn paintOps(self: *CanvasRenderingContext2D, ops: []const Verb, is_stroke: bool, evenodd: bool, exec: *Execution) void {
    if (ops.len == 0) return;
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const width = self._canvas.getWidth();
    const height = self._canvas.getHeight();
    if (width == 0 or height == 0) return;
    const rgba = if (is_stroke) self.strokeInk() else self.ink();
    const style = if (is_stroke) self._state.stroke_style else self._state.fill_style;
    const target = if (style == .color) pixels else exec.call_arena.alloc(u8, pixels.len) catch return;
    if (style != .color) @memset(target, 0);
    const prior = self.beginDraw(pixels, exec) catch return;
    defer self.endDraw(pixels, prior);
    _ = lp_canvas_paint(
        ops.ptr,
        ops.len,
        rgba[0],
        rgba[1],
        rgba[2],
        rgba[3],
        if (is_stroke) 1 else 0,
        if (is_stroke) self.deviceLineWidth() else 0,
        if (evenodd) 1 else 0,
        width,
        height,
        target.ptr,
    );
    if (style != .color) self.colorLayer(style, target, pixels);
    self._canvas._has_raster = true;
}

fn ink(self: *const CanvasRenderingContext2D) [4]u8 {
    return styleInk(self._state.fill_style, self._state.global_alpha);
}

fn strokeInk(self: *const CanvasRenderingContext2D) [4]u8 {
    return styleInk(self._state.stroke_style, self._state.global_alpha);
}

fn styleInk(style: context2d.Style, global_alpha: f64) [4]u8 {
    const base: [4]u8 = switch (style) {
        .color => |c| .{ c.r, c.g, c.b, c.a },
        else => .{ 0, 0, 0, 255 },
    };
    const scaled = @as(f64, @floatFromInt(base[3])) * global_alpha;
    const a: u8 = if (!std.math.isFinite(scaled))
        0
    else
        @intFromFloat(@round(std.math.clamp(scaled, 0.0, 255.0)));
    return .{ base[0], base[1], base[2], a };
}

fn finite6(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) bool {
    return std.math.isFinite(a) and std.math.isFinite(b) and std.math.isFinite(c) and std.math.isFinite(d) and std.math.isFinite(e) and std.math.isFinite(f);
}

fn arcSweep(start: f64, end_in: f64, ccw: bool) f64 {
    const tau = std.math.tau;
    var end = end_in;
    if (!ccw and end - start >= tau) end = start + tau;
    if (ccw and start - end >= tau) end = start - tau;
    if (!ccw and end < start) end += tau;
    if (ccw and end > start) end -= tau;
    return end - start;
}

pub fn getTextAlign(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.text_align);
}
pub fn setTextAlign(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setTextAlign(value);
}
pub fn getTextBaseline(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.text_baseline);
}
pub fn setTextBaseline(self: *CanvasRenderingContext2D, value: []const u8) void {
    @import("../../sdk_trace.zig").tapCall("canvas.textBaseline", "", value);
    self._state.setTextBaseline(value);
}
pub fn getLineCap(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.line_cap);
}
pub fn setLineCap(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setLineCap(value);
}
pub fn getLineJoin(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.line_join);
}
pub fn setLineJoin(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setLineJoin(value);
}
pub fn getImageSmoothingQuality(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.smoothing_quality);
}
pub fn setImageSmoothingQuality(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setSmoothing(value);
}
pub fn getDirection(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.direction);
}
pub fn setDirection(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setDirection(value);
}
pub fn getFontKerning(self: *const CanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.font_kerning);
}
pub fn setFontKerning(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setFontKerning(value);
}
pub fn getGlobalAlpha(self: *const CanvasRenderingContext2D) f64 {
    return self._state.global_alpha;
}
pub fn setGlobalAlpha(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setGlobalAlpha(value);
}
pub fn getLineWidth(self: *const CanvasRenderingContext2D) f64 {
    return self._state.line_width;
}
pub fn setLineWidth(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setLineWidth(value);
}
pub fn getMiterLimit(self: *const CanvasRenderingContext2D) f64 {
    return self._state.miter_limit;
}
pub fn setMiterLimit(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setMiterLimit(value);
}
pub fn getLineDashOffset(self: *const CanvasRenderingContext2D) f64 {
    return self._state.line_dash_offset;
}
pub fn setLineDashOffset(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setLineDashOffset(value);
}
pub fn getShadowBlur(self: *const CanvasRenderingContext2D) f64 {
    return self._state.shadow_blur;
}
pub fn setShadowBlur(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setShadowBlur(value);
}
pub fn getShadowOffsetX(self: *const CanvasRenderingContext2D) f64 {
    return self._state.shadow_offset_x;
}
pub fn setShadowOffsetX(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setShadowOffset(.x, value);
}
pub fn getShadowOffsetY(self: *const CanvasRenderingContext2D) f64 {
    return self._state.shadow_offset_y;
}
pub fn setShadowOffsetY(self: *CanvasRenderingContext2D, value: f64) void {
    self._state.setShadowOffset(.y, value);
}
pub fn getImageSmoothingEnabled(self: *const CanvasRenderingContext2D) bool {
    return self._state.image_smoothing;
}
pub fn setImageSmoothingEnabled(self: *CanvasRenderingContext2D, value: bool) void {
    self._state.image_smoothing = value;
}
pub fn getComposite(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.composite();
}
pub fn setComposite(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setComposite(value);
}
pub fn getFilter(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.filterValue();
}
pub fn setFilter(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setFilter(value);
}
pub fn getLetterSpacing(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.letterSpacing();
}
pub fn setLetterSpacing(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setLetterSpacing(value);
}
pub fn getWordSpacing(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.wordSpacing();
}
pub fn setWordSpacing(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setWordSpacing(value);
}
pub fn getShadowColor(self: *const CanvasRenderingContext2D) []const u8 {
    return self._state.shadowColor();
}
pub fn setShadowColor(self: *CanvasRenderingContext2D, value: []const u8) void {
    self._state.setShadowColor(value);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(CanvasRenderingContext2D);

    pub const Meta = struct {
        pub const name = "CanvasRenderingContext2D";

        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const canvas = bridge.accessor(CanvasRenderingContext2D.getCanvas, null, .{});
    pub const font = bridge.accessor(CanvasRenderingContext2D.getFont, CanvasRenderingContext2D.setFont, .{});
    pub const measureText = bridge.function(CanvasRenderingContext2D.measureText, .{});
    pub const setLineDash = bridge.function(CanvasRenderingContext2D.setLineDash, .{});
    pub const getLineDash = bridge.function(CanvasRenderingContext2D.getLineDash, .{});
    pub const lineDashOffset = bridge.accessor(CanvasRenderingContext2D.getLineDashOffset, CanvasRenderingContext2D.setLineDashOffset, .{});
    pub const roundRect = bridge.function(CanvasRenderingContext2D.roundRect, .{});
    pub const ellipse = bridge.function(CanvasRenderingContext2D.ellipse, .{});
    pub const isPointInPath = bridge.function(CanvasRenderingContext2D.isPointInPath, .{});
    pub const isPointInStroke = bridge.function(CanvasRenderingContext2D.isPointInStroke, .{});
    pub const createLinearGradient = bridge.function(CanvasRenderingContext2D.createLinearGradient, .{});
    pub const createRadialGradient = bridge.function(CanvasRenderingContext2D.createRadialGradient, .{});
    pub const createConicGradient = bridge.function(CanvasRenderingContext2D.createConicGradient, .{});
    pub const createPattern = bridge.function(CanvasRenderingContext2D.createPattern, .{});
    pub const shadowBlur = bridge.accessor(CanvasRenderingContext2D.getShadowBlur, CanvasRenderingContext2D.setShadowBlur, .{});
    pub const shadowColor = bridge.accessor(CanvasRenderingContext2D.getShadowColor, CanvasRenderingContext2D.setShadowColor, .{});
    pub const shadowOffsetX = bridge.accessor(CanvasRenderingContext2D.getShadowOffsetX, CanvasRenderingContext2D.setShadowOffsetX, .{});
    pub const shadowOffsetY = bridge.accessor(CanvasRenderingContext2D.getShadowOffsetY, CanvasRenderingContext2D.setShadowOffsetY, .{});
    pub const filter = bridge.accessor(CanvasRenderingContext2D.getFilter, CanvasRenderingContext2D.setFilter, .{});
    pub const imageSmoothingEnabled = bridge.accessor(CanvasRenderingContext2D.getImageSmoothingEnabled, CanvasRenderingContext2D.setImageSmoothingEnabled, .{});
    pub const imageSmoothingQuality = bridge.accessor(CanvasRenderingContext2D.getImageSmoothingQuality, CanvasRenderingContext2D.setImageSmoothingQuality, .{});
    pub const direction = bridge.accessor(CanvasRenderingContext2D.getDirection, CanvasRenderingContext2D.setDirection, .{});
    pub const letterSpacing = bridge.accessor(CanvasRenderingContext2D.getLetterSpacing, CanvasRenderingContext2D.setLetterSpacing, .{});
    pub const wordSpacing = bridge.accessor(CanvasRenderingContext2D.getWordSpacing, CanvasRenderingContext2D.setWordSpacing, .{});
    pub const fontKerning = bridge.accessor(CanvasRenderingContext2D.getFontKerning, CanvasRenderingContext2D.setFontKerning, .{});
    pub const globalAlpha = bridge.accessor(CanvasRenderingContext2D.getGlobalAlpha, CanvasRenderingContext2D.setGlobalAlpha, .{});
    pub const globalCompositeOperation = bridge.accessor(CanvasRenderingContext2D.getComposite, CanvasRenderingContext2D.setComposite, .{});
    pub const strokeStyle = bridge.accessor(CanvasRenderingContext2D.getStrokeStyle, CanvasRenderingContext2D.setStrokeStyle, .{});
    pub const lineWidth = bridge.accessor(CanvasRenderingContext2D.getLineWidth, CanvasRenderingContext2D.setLineWidth, .{});
    pub const lineCap = bridge.accessor(CanvasRenderingContext2D.getLineCap, CanvasRenderingContext2D.setLineCap, .{});
    pub const lineJoin = bridge.accessor(CanvasRenderingContext2D.getLineJoin, CanvasRenderingContext2D.setLineJoin, .{});
    pub const miterLimit = bridge.accessor(CanvasRenderingContext2D.getMiterLimit, CanvasRenderingContext2D.setMiterLimit, .{});
    pub const textAlign = bridge.accessor(CanvasRenderingContext2D.getTextAlign, CanvasRenderingContext2D.setTextAlign, .{});
    pub const textBaseline = bridge.accessor(CanvasRenderingContext2D.getTextBaseline, CanvasRenderingContext2D.setTextBaseline, .{});

    pub const fillStyle = bridge.accessor(CanvasRenderingContext2D.getFillStyle, CanvasRenderingContext2D.setFillStyle, .{});
    pub const createImageData = bridge.function(CanvasRenderingContext2D.createImageData, .{});

    pub const putImageData = bridge.function(CanvasRenderingContext2D.putImageData, .{});
    pub const drawImage = bridge.function(CanvasRenderingContext2D.drawImage, .{});
    pub const getImageData = bridge.function(CanvasRenderingContext2D.getImageData, .{});
    pub const save = bridge.function(CanvasRenderingContext2D.save, .{});
    pub const restore = bridge.function(CanvasRenderingContext2D.restore, .{});
    pub const scale = bridge.function(CanvasRenderingContext2D.scale, .{});
    pub const rotate = bridge.function(CanvasRenderingContext2D.rotate, .{});
    pub const translate = bridge.function(CanvasRenderingContext2D.translate, .{});
    pub const transform = bridge.function(CanvasRenderingContext2D.transform, .{});
    pub const setTransform = bridge.function(CanvasRenderingContext2D.setTransform, .{});
    pub const resetTransform = bridge.function(CanvasRenderingContext2D.resetTransform, .{});
    pub const clearRect = bridge.function(CanvasRenderingContext2D.clearRect, .{});
    pub const fillRect = bridge.function(CanvasRenderingContext2D.fillRect, .{});
    pub const strokeRect = bridge.function(CanvasRenderingContext2D.strokeRect, .{});
    pub const beginPath = bridge.function(CanvasRenderingContext2D.beginPath, .{});
    pub const closePath = bridge.function(CanvasRenderingContext2D.closePath, .{});
    pub const moveTo = bridge.function(CanvasRenderingContext2D.moveTo, .{});
    pub const lineTo = bridge.function(CanvasRenderingContext2D.lineTo, .{});
    pub const quadraticCurveTo = bridge.function(CanvasRenderingContext2D.quadraticCurveTo, .{});
    pub const bezierCurveTo = bridge.function(CanvasRenderingContext2D.bezierCurveTo, .{});
    pub const arc = bridge.function(CanvasRenderingContext2D.arc, .{});
    pub const arcTo = bridge.function(CanvasRenderingContext2D.arcTo, .{});
    pub const rect = bridge.function(CanvasRenderingContext2D.rect, .{});
    pub const fill = bridge.function(CanvasRenderingContext2D.fill, .{});
    pub const stroke = bridge.function(CanvasRenderingContext2D.stroke, .{});
    pub const clip = bridge.function(CanvasRenderingContext2D.clip, .{});
    pub const fillText = bridge.function(CanvasRenderingContext2D.fillText, .{});
    pub const strokeText = bridge.function(CanvasRenderingContext2D.strokeText, .{});
};

const testing = @import("../../../testing.zig");
test {
    _ = context2d;
}

test "WebApi: CanvasRenderingContext2D" {
    try testing.htmlRunner("canvas/canvas_rendering_context_2d.html", .{});
}

test "WebApi: Canvas bitmap and clips" {
    try testing.htmlRunner("canvas/bitmap_v2.html", .{});
}
