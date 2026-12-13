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

const ImageData = @import("../ImageData.zig");
const context2d = @import("context2d.zig");
const TextMetrics = @import("TextMetrics.zig");
const CanvasGradient = @import("CanvasGradient.zig");
const CanvasPattern = @import("CanvasPattern.zig");

const Execution = js.Execution;

/// This class doesn't implement a `constructor`.
/// It can be obtained with a call to `OffscreenCanvas#getContext`.
/// https://developer.mozilla.org/en-US/docs/Web/API/OffscreenCanvasRenderingContext2D
const OffscreenCanvasRenderingContext2D = @This();
_state: context2d.State = .{},

pub fn getFillStyle(self: *const OffscreenCanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._state.getStyle(.fill, exec);
}

pub fn setFillStyle(self: *OffscreenCanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._state.setStyle(.fill, value);
}

pub fn getStrokeStyle(self: *const OffscreenCanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._state.getStyle(.stroke, exec);
}

pub fn setStrokeStyle(self: *OffscreenCanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._state.setStyle(.stroke, value);
}

const WidthOrImageData = union(enum) {
    width: u32,
    image_data: *ImageData,
};

pub fn createImageData(
    _: *const OffscreenCanvasRenderingContext2D,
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

pub fn putImageData(_: *const OffscreenCanvasRenderingContext2D, _: *ImageData, _: f64, _: f64, _: ?f64, _: ?f64, _: ?f64, _: ?f64) void {}

pub fn getImageData(
    _: *const OffscreenCanvasRenderingContext2D,
    _: i32, // sx
    _: i32, // sy
    sw: i32,
    sh: i32,
    exec: *Execution,
) !*ImageData {
    if (sw <= 0 or sh <= 0) {
        return error.IndexSizeError;
    }
    const image_data = try ImageData.init(@intCast(sw), @intCast(sh), null, exec);
    if (@import("../../fingerprint.zig").hasCanvasNoise()) {
        if (exec.js.local) |local| {
            @import("../../fingerprint.zig").noiseRgba(image_data._data.local(local).slice(), image_data._width, image_data._height);
        }
    }
    if (exec.js.local) |local| {
        const rgba = image_data._data.local(local).slice();
        if (rgba.len <= 4 * 1024 * 1024) {
            if (@import("../../image_pixels.zig").encodePng(exec.arena, rgba, image_data._width, image_data._height)) |png| {
                @import("../../sdk_trace.zig").tapImage("canvas.getImageData", "", "image/png", image_data._width, image_data._height, png);
            } else |_| {}
        }
    }
    return image_data;
}

pub fn getFont(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.font();
}

pub fn setFont(self: *OffscreenCanvasRenderingContext2D, value: []const u8, exec: *const Execution) !void {
    return self._state.setFont(value, exec);
}

pub fn measureText(self: *const OffscreenCanvasRenderingContext2D, text: []const u8, exec: *const Execution) !*TextMetrics {
    return self._state.measureText(text, exec);
}

pub fn setLineDash(self: *OffscreenCanvasRenderingContext2D, segments: []const f64, exec: *const Execution) !void {
    return self._state.setLineDash(segments, exec);
}

pub fn getLineDash(self: *const OffscreenCanvasRenderingContext2D) []const f64 {
    return self._state.lineDash();
}

pub fn roundRect(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: ?js.Value) void {}
pub fn ellipse(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: ?bool) void {}
pub fn isPointInPath(_: *const OffscreenCanvasRenderingContext2D, _: js.Value, _: ?js.Value, _: ?js.Value, _: ?js.Value) bool {
    return false;
}
pub fn isPointInStroke(_: *const OffscreenCanvasRenderingContext2D, _: js.Value, _: ?js.Value, _: ?js.Value) bool {
    return false;
}

pub fn createLinearGradient(_: *const OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createRadialGradient(_: *const OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createConicGradient(_: *const OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, exec: *const Execution) !*CanvasGradient {
    return CanvasGradient.init(exec);
}

pub fn createPattern(_: *const OffscreenCanvasRenderingContext2D, _: js.Value, repetition_: ?[]const u8, exec: *const Execution) !*CanvasPattern {
    const repetition = repetition_ orelse "repeat";
    const known = [_][]const u8{ "", "repeat", "repeat-x", "repeat-y", "no-repeat" };
    for (known) |k| {
        if (std.mem.eql(u8, repetition, k)) return CanvasPattern.init(k, exec);
    }
    return error.SyntaxError;
}

pub fn save(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn restore(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn scale(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64) void {}
pub fn rotate(_: *OffscreenCanvasRenderingContext2D, _: f64) void {}
pub fn translate(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64) void {}
pub fn transform(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) void {}
pub fn setTransform(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) void {}
pub fn resetTransform(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn clearRect(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64) void {}
pub fn fillRect(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64) void {}
pub fn strokeRect(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64) void {}
pub fn beginPath(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn closePath(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn moveTo(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64) void {}
pub fn lineTo(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64) void {}
pub fn quadraticCurveTo(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64) void {}
pub fn bezierCurveTo(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) void {}
pub fn arc(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64, _: ?bool) void {}
pub fn arcTo(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64, _: f64) void {}
pub fn rect(_: *OffscreenCanvasRenderingContext2D, _: f64, _: f64, _: f64, _: f64) void {}
pub fn fill(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn stroke(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn clip(_: *OffscreenCanvasRenderingContext2D) void {}
pub fn fillText(_: *OffscreenCanvasRenderingContext2D, _: []const u8, _: f64, _: f64, _: ?f64) void {}
pub fn strokeText(_: *OffscreenCanvasRenderingContext2D, _: []const u8, _: f64, _: f64, _: ?f64) void {}

pub fn getTextAlign(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.text_align);
}
pub fn setTextAlign(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setTextAlign(value);
}
pub fn getTextBaseline(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.text_baseline);
}
pub fn setTextBaseline(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setTextBaseline(value);
}
pub fn getLineCap(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.line_cap);
}
pub fn setLineCap(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setLineCap(value);
}
pub fn getLineJoin(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.line_join);
}
pub fn setLineJoin(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setLineJoin(value);
}
pub fn getImageSmoothingQuality(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.smoothing_quality);
}
pub fn setImageSmoothingQuality(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setSmoothing(value);
}
pub fn getDirection(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.direction);
}
pub fn setDirection(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setDirection(value);
}
pub fn getFontKerning(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._state.font_kerning);
}
pub fn setFontKerning(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setFontKerning(value);
}
pub fn getGlobalAlpha(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.global_alpha;
}
pub fn setGlobalAlpha(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setGlobalAlpha(value);
}
pub fn getLineWidth(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.line_width;
}
pub fn setLineWidth(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setLineWidth(value);
}
pub fn getMiterLimit(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.miter_limit;
}
pub fn setMiterLimit(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setMiterLimit(value);
}
pub fn getLineDashOffset(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.line_dash_offset;
}
pub fn setLineDashOffset(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setLineDashOffset(value);
}
pub fn getShadowBlur(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.shadow_blur;
}
pub fn setShadowBlur(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setShadowBlur(value);
}
pub fn getShadowOffsetX(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.shadow_offset_x;
}
pub fn setShadowOffsetX(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setShadowOffset(.x, value);
}
pub fn getShadowOffsetY(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._state.shadow_offset_y;
}
pub fn setShadowOffsetY(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._state.setShadowOffset(.y, value);
}
pub fn getImageSmoothingEnabled(self: *const OffscreenCanvasRenderingContext2D) bool {
    return self._state.image_smoothing;
}
pub fn setImageSmoothingEnabled(self: *OffscreenCanvasRenderingContext2D, value: bool) void {
    self._state.image_smoothing = value;
}
pub fn getComposite(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.composite();
}
pub fn setComposite(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setComposite(value);
}
pub fn getFilter(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.filterValue();
}
pub fn setFilter(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setFilter(value);
}
pub fn getLetterSpacing(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.letterSpacing();
}
pub fn setLetterSpacing(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setLetterSpacing(value);
}
pub fn getWordSpacing(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.wordSpacing();
}
pub fn setWordSpacing(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setWordSpacing(value);
}
pub fn getShadowColor(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._state.shadowColor();
}
pub fn setShadowColor(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._state.setShadowColor(value);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(OffscreenCanvasRenderingContext2D);

    pub const Meta = struct {
        pub const name = "OffscreenCanvasRenderingContext2D";

        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const font = bridge.accessor(OffscreenCanvasRenderingContext2D.getFont, OffscreenCanvasRenderingContext2D.setFont, .{});
    pub const measureText = bridge.function(OffscreenCanvasRenderingContext2D.measureText, .{});
    pub const setLineDash = bridge.function(OffscreenCanvasRenderingContext2D.setLineDash, .{});
    pub const getLineDash = bridge.function(OffscreenCanvasRenderingContext2D.getLineDash, .{});
    pub const lineDashOffset = bridge.accessor(OffscreenCanvasRenderingContext2D.getLineDashOffset, OffscreenCanvasRenderingContext2D.setLineDashOffset, .{});
    pub const roundRect = bridge.function(OffscreenCanvasRenderingContext2D.roundRect, .{ .noop = true });
    pub const ellipse = bridge.function(OffscreenCanvasRenderingContext2D.ellipse, .{ .noop = true });
    pub const isPointInPath = bridge.function(OffscreenCanvasRenderingContext2D.isPointInPath, .{});
    pub const isPointInStroke = bridge.function(OffscreenCanvasRenderingContext2D.isPointInStroke, .{});
    pub const createLinearGradient = bridge.function(OffscreenCanvasRenderingContext2D.createLinearGradient, .{});
    pub const createRadialGradient = bridge.function(OffscreenCanvasRenderingContext2D.createRadialGradient, .{});
    pub const createConicGradient = bridge.function(OffscreenCanvasRenderingContext2D.createConicGradient, .{});
    pub const createPattern = bridge.function(OffscreenCanvasRenderingContext2D.createPattern, .{});
    pub const shadowBlur = bridge.accessor(OffscreenCanvasRenderingContext2D.getShadowBlur, OffscreenCanvasRenderingContext2D.setShadowBlur, .{});
    pub const shadowColor = bridge.accessor(OffscreenCanvasRenderingContext2D.getShadowColor, OffscreenCanvasRenderingContext2D.setShadowColor, .{});
    pub const shadowOffsetX = bridge.accessor(OffscreenCanvasRenderingContext2D.getShadowOffsetX, OffscreenCanvasRenderingContext2D.setShadowOffsetX, .{});
    pub const shadowOffsetY = bridge.accessor(OffscreenCanvasRenderingContext2D.getShadowOffsetY, OffscreenCanvasRenderingContext2D.setShadowOffsetY, .{});
    pub const filter = bridge.accessor(OffscreenCanvasRenderingContext2D.getFilter, OffscreenCanvasRenderingContext2D.setFilter, .{});
    pub const imageSmoothingEnabled = bridge.accessor(OffscreenCanvasRenderingContext2D.getImageSmoothingEnabled, OffscreenCanvasRenderingContext2D.setImageSmoothingEnabled, .{});
    pub const imageSmoothingQuality = bridge.accessor(OffscreenCanvasRenderingContext2D.getImageSmoothingQuality, OffscreenCanvasRenderingContext2D.setImageSmoothingQuality, .{});
    pub const direction = bridge.accessor(OffscreenCanvasRenderingContext2D.getDirection, OffscreenCanvasRenderingContext2D.setDirection, .{});
    pub const letterSpacing = bridge.accessor(OffscreenCanvasRenderingContext2D.getLetterSpacing, OffscreenCanvasRenderingContext2D.setLetterSpacing, .{});
    pub const wordSpacing = bridge.accessor(OffscreenCanvasRenderingContext2D.getWordSpacing, OffscreenCanvasRenderingContext2D.setWordSpacing, .{});
    pub const fontKerning = bridge.accessor(OffscreenCanvasRenderingContext2D.getFontKerning, OffscreenCanvasRenderingContext2D.setFontKerning, .{});
    pub const globalAlpha = bridge.accessor(OffscreenCanvasRenderingContext2D.getGlobalAlpha, OffscreenCanvasRenderingContext2D.setGlobalAlpha, .{});
    pub const globalCompositeOperation = bridge.accessor(OffscreenCanvasRenderingContext2D.getComposite, OffscreenCanvasRenderingContext2D.setComposite, .{});
    pub const strokeStyle = bridge.accessor(OffscreenCanvasRenderingContext2D.getStrokeStyle, OffscreenCanvasRenderingContext2D.setStrokeStyle, .{});
    pub const lineWidth = bridge.accessor(OffscreenCanvasRenderingContext2D.getLineWidth, OffscreenCanvasRenderingContext2D.setLineWidth, .{});
    pub const lineCap = bridge.accessor(OffscreenCanvasRenderingContext2D.getLineCap, OffscreenCanvasRenderingContext2D.setLineCap, .{});
    pub const lineJoin = bridge.accessor(OffscreenCanvasRenderingContext2D.getLineJoin, OffscreenCanvasRenderingContext2D.setLineJoin, .{});
    pub const miterLimit = bridge.accessor(OffscreenCanvasRenderingContext2D.getMiterLimit, OffscreenCanvasRenderingContext2D.setMiterLimit, .{});
    pub const textAlign = bridge.accessor(OffscreenCanvasRenderingContext2D.getTextAlign, OffscreenCanvasRenderingContext2D.setTextAlign, .{});
    pub const textBaseline = bridge.accessor(OffscreenCanvasRenderingContext2D.getTextBaseline, OffscreenCanvasRenderingContext2D.setTextBaseline, .{});

    pub const fillStyle = bridge.accessor(OffscreenCanvasRenderingContext2D.getFillStyle, OffscreenCanvasRenderingContext2D.setFillStyle, .{});
    pub const createImageData = bridge.function(OffscreenCanvasRenderingContext2D.createImageData, .{});

    pub const putImageData = bridge.function(OffscreenCanvasRenderingContext2D.putImageData, .{ .noop = true });
    pub const getImageData = bridge.function(OffscreenCanvasRenderingContext2D.getImageData, .{});
    pub const save = bridge.function(OffscreenCanvasRenderingContext2D.save, .{ .noop = true });
    pub const restore = bridge.function(OffscreenCanvasRenderingContext2D.restore, .{ .noop = true });
    pub const scale = bridge.function(OffscreenCanvasRenderingContext2D.scale, .{ .noop = true });
    pub const rotate = bridge.function(OffscreenCanvasRenderingContext2D.rotate, .{ .noop = true });
    pub const translate = bridge.function(OffscreenCanvasRenderingContext2D.translate, .{ .noop = true });
    pub const transform = bridge.function(OffscreenCanvasRenderingContext2D.transform, .{ .noop = true });
    pub const setTransform = bridge.function(OffscreenCanvasRenderingContext2D.setTransform, .{ .noop = true });
    pub const resetTransform = bridge.function(OffscreenCanvasRenderingContext2D.resetTransform, .{ .noop = true });
    pub const clearRect = bridge.function(OffscreenCanvasRenderingContext2D.clearRect, .{ .noop = true });
    pub const fillRect = bridge.function(OffscreenCanvasRenderingContext2D.fillRect, .{ .noop = true });
    pub const strokeRect = bridge.function(OffscreenCanvasRenderingContext2D.strokeRect, .{ .noop = true });
    pub const beginPath = bridge.function(OffscreenCanvasRenderingContext2D.beginPath, .{ .noop = true });
    pub const closePath = bridge.function(OffscreenCanvasRenderingContext2D.closePath, .{ .noop = true });
    pub const moveTo = bridge.function(OffscreenCanvasRenderingContext2D.moveTo, .{ .noop = true });
    pub const lineTo = bridge.function(OffscreenCanvasRenderingContext2D.lineTo, .{ .noop = true });
    pub const quadraticCurveTo = bridge.function(OffscreenCanvasRenderingContext2D.quadraticCurveTo, .{ .noop = true });
    pub const bezierCurveTo = bridge.function(OffscreenCanvasRenderingContext2D.bezierCurveTo, .{ .noop = true });
    pub const arc = bridge.function(OffscreenCanvasRenderingContext2D.arc, .{ .noop = true });
    pub const arcTo = bridge.function(OffscreenCanvasRenderingContext2D.arcTo, .{ .noop = true });
    pub const rect = bridge.function(OffscreenCanvasRenderingContext2D.rect, .{ .noop = true });
    pub const fill = bridge.function(OffscreenCanvasRenderingContext2D.fill, .{ .noop = true });
    pub const stroke = bridge.function(OffscreenCanvasRenderingContext2D.stroke, .{ .noop = true });
    pub const clip = bridge.function(OffscreenCanvasRenderingContext2D.clip, .{ .noop = true });
    pub const fillText = bridge.function(OffscreenCanvasRenderingContext2D.fillText, .{ .noop = true });
    pub const strokeText = bridge.function(OffscreenCanvasRenderingContext2D.strokeText, .{ .noop = true });
};
