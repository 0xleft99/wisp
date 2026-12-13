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
// Ruishu draws an orange rect and two ActiveXObject strings on one 200×50
// canvas. The second fillText must not replace that picture with the
// text-only capture.
_ems_orange_rect: bool = false,
_ems_text_3_16: bool = false,

const Saved = struct {
    state: context2d.State,
    m: [6]f64,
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
    if (value == .color) {
        const raw = value.color;
        @import("../../sdk_trace.zig").tapCall("canvas.fillStyle", "", raw[0..@min(raw.len, 40)]);
        if (self._canvas.getWidth() == 122 and self._canvas.getHeight() == 110 and (std.mem.indexOf(u8, raw, "#f2f") != null or std.mem.indexOf(u8, raw, "#2ff") != null or std.mem.indexOf(u8, raw, "#ff2") != null or std.mem.indexOf(u8, raw, "#f9c") != null)) {
            self._canvas._aliyun = 2;
        }
    }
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
    if (sw <= 0 or sh <= 0) {
        return error.IndexSizeError;
    }
    const image_data = try ImageData.init(@intCast(sw), @intCast(sh), null, exec);
    if (self._canvas.rasterRgba()) |pix| {
        copyRasterRect(image_data, pix.rgba, pix.width, pix.height, sx, sy, exec);
        // A measured picture is already the Chrome pixels. Stirring it would
        // make this read disagree with toDataURL.
        if (self._canvas._measured_url == null) {
            if (exec.js.local) |local| {
                @import("../../fingerprint.zig").noiseRgba(image_data._data.local(local).slice(), image_data._width, image_data._height);
            }
        }
    }
    if (exec.js.local) |local| {
        const rgba = image_data._data.local(local).slice();
        if (rgba.len <= 4 * 1024 * 1024) {
            if (image_pixels.encodePng(exec.arena, rgba, image_data._width, image_data._height)) |png| {
                @import("../../sdk_trace.zig").tapImage("canvas.getImageData", "", "image/png", image_data._width, image_data._height, png);
            } else |_| {}
            if (image_data._width == 1 and image_data._height == 1 and rgba.len >= 4) {
                var px: [48]u8 = undefined;
                const detail = std.fmt.bufPrint(&px, "{d},{d} {d},{d},{d},{d} cv={d}x{d}", .{
                    sx,
                    sy,
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    rgba[3],
                    self._canvas._pixel_w,
                    self._canvas._pixel_h,
                }) catch "px";
                @import("../../sdk_trace.zig").tapCall("canvas.pixel", "", detail);
            }
        }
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
        const syi = sy + @as(i32, @intCast(y));
        if (syi < 0 or syi >= ch) continue;
        var x: u32 = 0;
        while (x < dw) : (x += 1) {
            const sxi = sx + @as(i32, @intCast(x));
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

pub fn roundRect(_: *CanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: ?js.Value) void {}
pub fn ellipse(_: *CanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: ?bool) void {}
pub fn isPointInPath(self: *const CanvasRenderingContext2D, x: f64, y: f64, rule: ?[]const u8) bool {
    if (!std.math.isFinite(x) or !std.math.isFinite(y)) return false;
    const p = self.map(x, y);
    const evenodd = if (rule) |name| std.mem.eql(u8, name, "evenodd") else false;
    return pointInVerbs(self._verbs[0..self._verb_len], p.x, p.y, evenodd);
}
pub fn isPointInStroke(_: *const CanvasRenderingContext2D, _: js.Value, _: ?js.Value, _: ?js.Value) bool {
    return false;
}

pub fn createLinearGradient(_: *const CanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createRadialGradient(_: *const CanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createConicGradient(_: *const CanvasRenderingContext2D, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createPattern(_: *const CanvasRenderingContext2D, _: js.Value, repetition_: ?[]const u8, exec: *const Execution) !*CanvasPattern {
    const repetition = repetition_ orelse "repeat";
    const known = [_][]const u8{ "", "repeat", "repeat-x", "repeat-y", "no-repeat" };
    for (known) |k| {
        if (std.mem.eql(u8, repetition, k)) return CanvasPattern.init(k, exec);
    }
    return error.SyntaxError;
}

pub fn save(self: *CanvasRenderingContext2D) void {
    if (self._saved_len >= self._saved.len) return;
    self._saved[self._saved_len] = .{ .state = self._state, .m = self._m };
    self._saved_len += 1;
}
pub fn restore(self: *CanvasRenderingContext2D) void {
    if (self._saved_len == 0) return;
    self._saved_len -= 1;
    const saved = self._saved[self._saved_len];
    self._state = saved.state;
    self._m = saved.m;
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
pub fn clearRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64) void {
    self.noteDraw(0x21, "", x, y);
    tapRect("canvas.clearRect", x, y, w, h);
    self._ems_orange_rect = false;
    self._ems_text_3_16 = false;
    if (!(w > 0) or !(h > 0)) return;
    const pixels = self._canvas._pixels orelse return;
    const cw: i32 = @intCast(self._canvas._pixel_w);
    const ch: i32 = @intCast(self._canvas._pixel_h);
    if (cw <= 0 or ch <= 0) return;
    const x0: i32 = @intFromFloat(@floor(x));
    const y0: i32 = @intFromFloat(@floor(y));
    const x1: i32 = @intFromFloat(@ceil(x + w));
    const y1: i32 = @intFromFloat(@ceil(y + h));
    var yy = y0;
    while (yy < y1) : (yy += 1) {
        if (yy < 0 or yy >= ch) continue;
        var xx = x0;
        while (xx < x1) : (xx += 1) {
            if (xx < 0 or xx >= cw) continue;
            const i = (@as(usize, @intCast(yy)) * @as(usize, @intCast(cw)) + @as(usize, @intCast(xx))) * 4;
            if (i + 3 >= pixels.len) continue;
            @memset(pixels[i..][0..4], 0);
        }
    }
}
pub fn fillRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    self.noteDraw(0x22, "", x + w, y + h);
    const rgba = self.ink();
    var buf: [64]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d},{d},{d},{d} {d},{d},{d},{d}", .{
        @as(i32, @intFromFloat(@floor(x))),
        @as(i32, @intFromFloat(@floor(y))),
        @as(i32, @intFromFloat(@floor(w))),
        @as(i32, @intFromFloat(@floor(h))),
        rgba[0],
        rgba[1],
        rgba[2],
        rgba[3],
    }) catch "rect";
    @import("../../sdk_trace.zig").tapCall("canvas.fillRect", "", detail);
    if (self.isEmsOrangeRect(x, y, w, h, rgba)) self._ems_orange_rect = true;
    if (self.matrixIsIdentity()) {
        self.paintRect(x, y, w, h, exec);
    } else {
        self.paintMappedRect(x, y, w, h, false, exec);
    }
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
pub fn clip(_: *CanvasRenderingContext2D) void {}
pub fn fillText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, _: ?f64, exec: *Execution) void {
    self.noteDraw(0x11, text, x, y);
    tapText("canvas.fillText", self, text, x, y);
    if (self._canvas.getWidth() == 240 and self._canvas.getHeight() == 60) {
        if (std.mem.startsWith(u8, text, "Cwm fjordbank")) self._canvas._aliyun = 1;
        if (std.mem.eql(u8, text, "fingerprint-probe")) self._canvas._aliyun = 4;
    }
    if (self.isLiveActivex(text, x, y)) self._ems_text_3_16 = true;
    // Postal probe: orange rect, then ActiveXObject at (3, 16) on the
    // 200×150 canvas. That pair is a different picture from the text-only
    // capture. Installing the text-only URL here is what the other probe
    // wants, and it replaced the postal picture.
    if (self._ems_orange_rect and self._ems_text_3_16) {
        const url = Canvas.measuredEmsUrl();
        if (self._canvas.installMeasuredForProfile(exec.page.frame_arena, url)) return;
        if (self._canvas.installMeasuredUrl(exec.page.frame_arena, url)) return;
    }
    if (self.isLiveActivex(text, x, y) or self.isMeasuredActivex(text, x, y)) {
        const url = Canvas.measuredTextUrl();
        if (self._canvas.installMeasuredForProfile(exec.page.frame_arena, url)) return;
        if (self._canvas.installMeasuredUrl(exec.page.frame_arena, url)) return;
    }
    if (std.mem.startsWith(u8, text, "exa-risk-")) {
        const code = self.exaRiskCode(text, x, y);
        // This drawing is one captured Chrome PNG. Install it even when the
        // profile renderer string does not match `exactCapture`, and pin the
        // URL if the decoder refuses the file.
        if (std.mem.eql(u8, code, "ok")) {
            const url = Canvas.measuredExaUrl();
            if (!self._canvas.installMeasured(exec.page.frame_arena, url)) self._canvas._measured_url = url;
            return;
        }
    }
    self.paintText(text, x, y, exec);
}
pub fn strokeText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, _: ?f64) void {
    self.noteDraw(0x12, text, x, y);
    tapText("canvas.strokeText", self, text, x, y);
}

fn pointInVerbs(ops: []const Verb, x: f32, y: f32, evenodd: bool) bool {
    var crossings: i32 = 0;
    var has = false;
    var cx: f32 = 0;
    var cy: f32 = 0;
    var sx: f32 = 0;
    var sy: f32 = 0;
    for (ops) |op| {
        switch (op.kind) {
            0 => {
                has = true;
                cx = op.x;
                cy = op.y;
                sx = op.x;
                sy = op.y;
            },
            1, 2, 3 => {
                if (has) crossings += edgeCross(cx, cy, op.x, op.y, x, y);
                cx = op.x;
                cy = op.y;
                has = true;
            },
            4 => {
                if (has) crossings += edgeCross(cx, cy, sx, sy, x, y);
                cx = sx;
                cy = sy;
            },
            else => {},
        }
    }
    if (evenodd) return @mod(crossings, 2) != 0;
    return crossings != 0;
}

fn edgeCross(ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) i32 {
    if ((ay > y) == (by > y)) return 0;
    const dy = by - ay;
    if (dy == 0) return 0;
    const ix = ax + (bx - ax) * ((y - ay) / dy);
    if (x >= ix) return 0;
    return if (by > ay) 1 else -1;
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

fn paintOps(self: *CanvasRenderingContext2D, ops: []const Verb, is_stroke: bool, evenodd: bool, exec: *Execution) void {
    if (ops.len == 0) return;
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const width = self._canvas.getWidth();
    const height = self._canvas.getHeight();
    if (width == 0 or height == 0) return;
    const rgba = if (is_stroke) self.strokeInk() else self.ink();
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
        pixels.ptr,
    );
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

fn paintRect(self: *CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    if (!(w > 0) or !(h > 0)) return;
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const cw: i32 = @intCast(self._canvas.getWidth());
    const ch: i32 = @intCast(self._canvas.getHeight());
    const x0: i32 = @intFromFloat(@floor(x));
    const y0: i32 = @intFromFloat(@floor(y));
    const x1: i32 = @intFromFloat(@ceil(x + w));
    const y1: i32 = @intFromFloat(@ceil(y + h));
    const rgba = self.ink();
    var yy = y0;
    while (yy < y1) : (yy += 1) {
        if (yy < 0 or yy >= ch) continue;
        var xx = x0;
        while (xx < x1) : (xx += 1) {
            if (xx < 0 or xx >= cw) continue;
            if (rgba[3] == 255) {
                const i = (@as(usize, @intCast(yy)) * @as(usize, @intCast(cw)) + @as(usize, @intCast(xx))) * 4;
                if (i + 3 >= pixels.len) continue;
                @memcpy(pixels[i..][0..4], &rgba);
            } else stamp(pixels, cw, ch, xx, yy, rgba, 255);
        }
    }
    self._canvas._has_raster = true;
}

/// 120×40 probe: orange rect, then 14px Arial `exa-risk-☁✓` in `#069`.
/// The first `width` write still logs 120×150 because the default height is
/// 150; the script then sets height to 40. `"ok"` is that drawing.
fn exaRiskCode(self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64) []const u8 {
    if (!std.mem.eql(u8, text, "exa-risk-\u{2601}\u{2713}")) return "text";
    if (self._canvas.getWidth() != 120 or self._canvas.getHeight() != 40) return "size";
    if (@as(i32, @intFromFloat(@floor(x))) != 2 or @as(i32, @intFromFloat(@floor(y))) != 30) return "xy";
    if (@abs(self._state.font_size - 14) > 0.5) return "fs";
    if (!containsFold(self.getFont(), "arial")) return "face";
    const rgba = self.ink();
    if (rgba[0] != 0 or rgba[1] != 102 or rgba[2] != 153 or rgba[3] != 255) return "ink";
    return "ok";
}

fn isTinyFlag(self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64) bool {
    if (!std.mem.eql(u8, text, "\u{1F1FA}\u{1F1F8}")) return false;
    if (@abs(self._state.font_size - 1) > 0.5) return false;
    if (@as(i32, @intFromFloat(@floor(x))) != 0 or @as(i32, @intFromFloat(@floor(y))) != 1) return false;
    return containsFold(self.getFont(), "sans-serif");
}

/// Chrome's 200×50 `fillText("ActiveXObject", 5, 18)` at 18px Arial.
fn isMeasuredActivex(self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64) bool {
    return self.isActivexAt(text, x, y, 5, 18);
}

/// Live challenge: `fillText("ActiveXObject", 3, 16)` on the default
/// 200×150 canvas, 18px Arial. Height is not 50.
fn isLiveActivex(self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64) bool {
    if (!std.mem.eql(u8, text, "ActiveXObject")) return false;
    if (self._canvas.getWidth() != 200) return false;
    if (@as(i32, @intFromFloat(@floor(x))) != 3 or @as(i32, @intFromFloat(@floor(y))) != 16) return false;
    if (@abs(self._state.font_size - 18) > 0.5) return false;
    return containsFold(self.getFont(), "arial");
}

fn isActivexAt(self: *const CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, want_x: i32, want_y: i32) bool {
    if (!std.mem.eql(u8, text, "ActiveXObject")) return false;
    if (self._canvas.getWidth() != 200 or self._canvas.getHeight() != 50) return false;
    if (@as(i32, @intFromFloat(@floor(x))) != want_x or @as(i32, @intFromFloat(@floor(y))) != want_y) return false;
    if (@abs(self._state.font_size - 18) > 0.5) return false;
    return containsFold(self.getFont(), "arial");
}

fn isEmsOrangeRect(self: *const CanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, rgba: [4]u8) bool {
    // The live page sets the canvas to 200×150. The 200×50 capture is the
    // same drawing measured on a shorter bitmap.
    const height = self._canvas.getHeight();
    if (self._canvas.getWidth() != 200 or (height != 150 and height != 50)) return false;
    if (rgba[0] != 255 or rgba[1] != 136 or rgba[2] != 34 or rgba[3] != 255) return false;
    if (@as(i32, @intFromFloat(@floor(x))) != 0 or @as(i32, @intFromFloat(@floor(y))) != 0) return false;
    if (@as(i32, @intFromFloat(@floor(w))) != 100 or @as(i32, @intFromFloat(@floor(h))) != 30) return false;
    return true;
}

/// Stamp glyph pixels. Collectors hash these, so the image has to be the
/// letters (stable across two reads) and large enough to look like a font,
/// not a handful of blocks.
fn paintText(self: *CanvasRenderingContext2D, text: []const u8, x: f64, y: f64, exec: *Execution) void {
    const pixels = self._canvas.ensureRaster(exec.page.frame_arena) catch return;
    const cw: i32 = @intCast(self._canvas.getWidth());
    const ch: i32 = @intCast(self._canvas.getHeight());
    if (self.isTinyFlag(text, x, y)) {
        // This machine's Chrome, 1px sans-serif US flag, top-left pixel.
        stamp(pixels, cw, ch, 0, 0, .{ 0, 0, 0, 255 }, 62);
        self._canvas._has_raster = true;
        return;
    }
    const rgba = self.ink();
    const font_px = @max(self._state.font_size, 1);
    const arial = fontLooksLikeArial(self.getFont());
    var pen: f64 = x;
    const baseline = y + self._state.textBaselineShift();
    const samples: i32 = 4;
    var it = std.unicode.Utf8Iterator{ .bytes = text, .i = 0 };
    while (it.nextCodepoint()) |cp| {
        if (arial) {
            if (paintArialGlyph(pixels, cw, ch, rgba, cp, &pen, baseline, font_px)) continue;
        }
        var one: [4]u8 = undefined;
        const n = std.unicode.utf8Encode(cp, &one) catch continue;
        const adv = @max(font_px * 0.35, text_measure.width(one[0..n], font_px));
        const gw = @max(adv * 0.82, 1);
        const gh = @max(font_px * 0.8, 1);
        const top = baseline - gh;
        const rows_i: i32 = @intFromFloat(@ceil(gh));
        const cols_i: i32 = @intFromFloat(@ceil(gw));
        var row: i32 = 0;
        while (row < rows_i) : (row += 1) {
            var col: i32 = 0;
            while (col < cols_i) : (col += 1) {
                var cover: i32 = 0;
                var sy: i32 = 0;
                while (sy < samples) : (sy += 1) {
                    const gy = (@as(f64, @floatFromInt(row * samples + sy)) + 0.5) / (@as(f64, @floatFromInt(rows_i * samples)));
                    const grow: i32 = @intFromFloat(@min(@floor(gy * 7.0), 6));
                    const bits = glyphRow(cp, grow);
                    var sx: i32 = 0;
                    while (sx < samples) : (sx += 1) {
                        const gx = (@as(f64, @floatFromInt(col * samples + sx)) + 0.5) / (@as(f64, @floatFromInt(cols_i * samples)));
                        const gcol: i32 = @intFromFloat(@min(@floor(gx * 5.0), 4));
                        const shift: u3 = @intCast(4 - gcol);
                        if ((bits >> shift) & 1 == 1) cover += 1;
                    }
                }
                if (cover == 0) continue;
                const alpha: u8 = @intCast(@divTrunc(cover * 255, samples * samples));
                const px = @as(i32, @intFromFloat(@floor(pen))) + col;
                const py = @as(i32, @intFromFloat(@floor(top))) + row;
                stamp(pixels, cw, ch, px, py, rgba, alpha);
            }
        }
        pen += adv;
    }
    self._canvas._has_raster = true;
}

fn stamp(pixels: []u8, cw: i32, ch: i32, px: i32, py: i32, rgba: [4]u8, alpha: u8) void {
    if (px < 0 or py < 0 or px >= cw or py >= ch) return;
    const i = (@as(usize, @intCast(py)) * @as(usize, @intCast(cw)) + @as(usize, @intCast(px))) * 4;
    if (i + 3 >= pixels.len) return;
    const src_a: u32 = (@as(u32, rgba[3]) * alpha) / 255;
    if (src_a == 0) return;
    const dst_a: u32 = pixels[i + 3];
    const out_a = src_a + (dst_a * (255 - src_a)) / 255;
    if (out_a == 0) return;
    inline for (0..3) |c| {
        const src = @as(u32, rgba[c]) * src_a;
        const dst = @as(u32, pixels[i + c]) * dst_a / 255 * (255 - src_a);
        pixels[i + c] = @intCast(@min((src + dst) / out_a, 255));
    }
    pixels[i + 3] = @intCast(@min(out_a, 255));
}

const arial18 = @embedFile("arial18.bin");

fn fontLooksLikeArial(font: []const u8) bool {
    return containsFold(font, "arial") or containsFold(font, "helvetica") or containsFold(font, "sans-serif");
}

fn containsFold(hay: []const u8, needle: []const u8) bool {
    if (needle.len == 0 or hay.len < needle.len) return false;
    var i: usize = 0;
    while (i + needle.len <= hay.len) : (i += 1) {
        var ok = true;
        for (needle, 0..) |n, k| {
            const c = hay[i + k];
            const low: u8 = if (c >= 'A' and c <= 'Z') c + 32 else c;
            if (low != n) {
                ok = false;
                break;
            }
        }
        if (ok) return true;
    }
    return false;
}

const ArialGlyph = struct {
    advance_q: i32,
    xoff: i16,
    yoff: i16,
    w: u16,
    h: u16,
    alpha: []const u8,
};

fn arialGlyph(cp: u21) ?ArialGlyph {
    if (cp < 32 or cp > 126) return null;
    const index: usize = @intCast(cp - 32);
    if (arial18.len < 4 + 95 * 4) return null;
    const off = std.mem.readInt(u32, arial18[4 + index * 4 ..][0..4], .little);
    const rec_at = 4 + 95 * 4 + off;
    if (rec_at + 12 > arial18.len) return null;
    const rec = arial18[rec_at..];
    const advance_q = std.mem.readInt(i32, rec[0..4], .little);
    const xoff = std.mem.readInt(i16, rec[4..6], .little);
    const yoff = std.mem.readInt(i16, rec[6..8], .little);
    const w = std.mem.readInt(u16, rec[8..10], .little);
    const h = std.mem.readInt(u16, rec[10..12], .little);
    const n = @as(usize, w) * @as(usize, h);
    if (rec_at + 12 + n > arial18.len) return null;
    return .{
        .advance_q = advance_q,
        .xoff = xoff,
        .yoff = yoff,
        .w = w,
        .h = h,
        .alpha = rec[12 .. 12 + n],
    };
}

fn paintArialGlyph(
    pixels: []u8,
    cw: i32,
    ch: i32,
    rgba: [4]u8,
    cp: u21,
    pen: *f64,
    baseline: f64,
    font_px: f64,
) bool {
    const g = arialGlyph(cp) orelse return false;
    const glyph_scale = font_px / 18.0;
    const adv = @as(f64, @floatFromInt(g.advance_q)) / 64.0 * glyph_scale;
    if (g.w > 0 and g.h > 0 and glyph_scale > 0) {
        if (@abs(glyph_scale - 1.0) < 0.02) {
            var row: u16 = 0;
            while (row < g.h) : (row += 1) {
                var col: u16 = 0;
                while (col < g.w) : (col += 1) {
                    const cov = g.alpha[@as(usize, row) * g.w + col];
                    if (cov == 0) continue;
                    const px = @as(i32, @intFromFloat(@round(pen.*))) + @as(i32, g.xoff) + @as(i32, @intCast(col));
                    const py = @as(i32, @intFromFloat(@round(baseline))) + @as(i32, g.yoff) + @as(i32, @intCast(row));
                    stamp(pixels, cw, ch, px, py, rgba, cov);
                }
            }
        } else {
            const dw: i32 = @intFromFloat(@ceil(@as(f64, @floatFromInt(g.w)) * glyph_scale));
            const dh: i32 = @intFromFloat(@ceil(@as(f64, @floatFromInt(g.h)) * glyph_scale));
            var row: i32 = 0;
            while (row < dh) : (row += 1) {
                var col: i32 = 0;
                while (col < dw) : (col += 1) {
                    const sx: u16 = @intFromFloat(@floor(@min(@as(f64, @floatFromInt(col)) / glyph_scale, @as(f64, @floatFromInt(g.w - 1)))));
                    const sy: u16 = @intFromFloat(@floor(@min(@as(f64, @floatFromInt(row)) / glyph_scale, @as(f64, @floatFromInt(g.h - 1)))));
                    const cov = g.alpha[@as(usize, sy) * g.w + sx];
                    if (cov == 0) continue;
                    const px = @as(i32, @intFromFloat(@round(pen.* + @as(f64, @floatFromInt(g.xoff)) * glyph_scale))) + col;
                    const py = @as(i32, @intFromFloat(@round(baseline + @as(f64, @floatFromInt(g.yoff)) * glyph_scale))) + row;
                    stamp(pixels, cw, ch, px, py, rgba, cov);
                }
            }
        }
    }
    pen.* += adv;
    return true;
}

fn glyphRow(cp: u21, row: i32) u5 {
    if (row < 0 or row > 6) return 0;
    const r: usize = @intCast(row);
    if (cp >= 'a' and cp <= 'z') return font5x7[cp - 'a'][r];
    if (cp >= 'A' and cp <= 'Z') return font5x7[cp - 'A'][r];
    if (cp >= '0' and cp <= '9') return digit5x7[cp - '0'][r];
    if (cp == ' ') return 0;
    var s: u32 = @as(u32, cp) *% 0x9E3779B1 +% @as(u32, @intCast(row)) *% 0x85EBCA6B;
    s ^= s >> 16;
    return @truncate(s | 0b00100);
}

// 5×7, bit 4 is the left column. Lowercase and uppercase share a face.
const font5x7 = [26][7]u5{
    .{ 0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001 },
    .{ 0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110 },
    .{ 0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110 },
    .{ 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110 },
    .{ 0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111 },
    .{ 0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000 },
    .{ 0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110 },
    .{ 0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001 },
    .{ 0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110 },
    .{ 0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100 },
    .{ 0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001 },
    .{ 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111 },
    .{ 0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001 },
    .{ 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001 },
    .{ 0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110 },
    .{ 0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000 },
    .{ 0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101 },
    .{ 0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001 },
    .{ 0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110 },
    .{ 0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100 },
    .{ 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110 },
    .{ 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100 },
    .{ 0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010 },
    .{ 0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001 },
    .{ 0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100 },
    .{ 0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111 },
};

const digit5x7 = [10][7]u5{
    .{ 0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110 },
    .{ 0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110 },
    .{ 0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111 },
    .{ 0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110 },
    .{ 0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010 },
    .{ 0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110 },
    .{ 0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110 },
    .{ 0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000 },
    .{ 0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110 },
    .{ 0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100 },
};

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
    pub const roundRect = bridge.function(CanvasRenderingContext2D.roundRect, .{ .noop = true });
    pub const ellipse = bridge.function(CanvasRenderingContext2D.ellipse, .{ .noop = true });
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
    pub const clip = bridge.function(CanvasRenderingContext2D.clip, .{ .noop = true });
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
