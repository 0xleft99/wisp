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
_paint: @import("CanvasRenderingContext2D.zig"),
_owner: *@import("OffscreenCanvas.zig"),

pub fn getCanvas(self: *const OffscreenCanvasRenderingContext2D) *@import("OffscreenCanvas.zig") {
    return self._owner;
}

pub fn getFillStyle(self: *const OffscreenCanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._paint._state.getStyle(.fill, exec);
}

pub fn setFillStyle(self: *OffscreenCanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._paint._state.setStyle(.fill, value);
}

pub fn getStrokeStyle(self: *const OffscreenCanvasRenderingContext2D, exec: *const Execution) !context2d.StyleOutput {
    return self._paint._state.getStyle(.stroke, exec);
}

pub fn setStrokeStyle(self: *OffscreenCanvasRenderingContext2D, value: context2d.StyleInput) void {
    self._paint._state.setStyle(.stroke, value);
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

pub fn putImageData(self: *OffscreenCanvasRenderingContext2D, data: *ImageData, x: f64, y: f64, a: ?f64, b: ?f64, c: ?f64, d: ?f64, exec: *Execution) void {
    self._paint.putImageData(data, x, y, a, b, c, d, exec);
}
pub fn getImageData(self: *const OffscreenCanvasRenderingContext2D, x: i32, y: i32, w: i32, h: i32, exec: *Execution) !*ImageData {
    return self._paint.getImageData(x, y, w, h, exec);
}
pub fn getFont(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.font();
}

pub fn setFont(self: *OffscreenCanvasRenderingContext2D, value: []const u8, exec: *const Execution) !void {
    return self._paint._state.setFont(value, exec);
}

pub fn measureText(self: *const OffscreenCanvasRenderingContext2D, text: []const u8, exec: *const Execution) !*TextMetrics {
    return self._paint._state.measureText(text, exec);
}

pub fn setLineDash(self: *OffscreenCanvasRenderingContext2D, segments: []const f64, exec: *const Execution) !void {
    return self._paint._state.setLineDash(segments, exec);
}

pub fn getLineDash(self: *const OffscreenCanvasRenderingContext2D) []const f64 {
    return self._paint._state.lineDash();
}

pub fn roundRect(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, radii: ?js.Value) !void {
    return self._paint.roundRect(x, y, w, h, radii);
}
pub fn ellipse(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, rx: f64, ry: f64, rotation: f64, start: f64, end: f64, ccw: ?bool) !void {
    return self._paint.ellipse(x, y, rx, ry, rotation, start, end, ccw);
}
pub fn isPointInPath(self: *const OffscreenCanvasRenderingContext2D, x: f64, y: f64, rule: ?[]const u8) bool {
    return self._paint.isPointInPath(x, y, rule);
}
pub fn isPointInStroke(self: *const OffscreenCanvasRenderingContext2D, x: f64, y: f64) bool {
    return self._paint.isPointInStroke(x, y);
}
pub fn createLinearGradient(self: *const OffscreenCanvasRenderingContext2D, x: f64, y: f64, a: f64, b: f64, exec: *const Execution) !*CanvasGradient {
    return self._paint.createLinearGradient(x, y, a, b, exec);
}
pub fn createRadialGradient(self: *const OffscreenCanvasRenderingContext2D, x: f64, y: f64, r: f64, a: f64, b: f64, s: f64, exec: *const Execution) !*CanvasGradient {
    return self._paint.createRadialGradient(x, y, r, a, b, s, exec);
}
pub fn createConicGradient(self: *const OffscreenCanvasRenderingContext2D, angle: f64, x: f64, y: f64, exec: *const Execution) !*CanvasGradient {
    return self._paint.createConicGradient(angle, x, y, exec);
}
pub fn createPattern(self: *const OffscreenCanvasRenderingContext2D, source: js.Value, repetition: ?[]const u8, exec: *const Execution) !*CanvasPattern {
    return self._paint.createPattern(source, repetition, exec);
}

pub fn save(self: *OffscreenCanvasRenderingContext2D) void {
    return self._paint.save();
}
pub fn restore(self: *OffscreenCanvasRenderingContext2D) void {
    return self._paint.restore();
}
pub fn scale(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64) void {
    return self._paint.scale(x, y);
}
pub fn rotate(self: *OffscreenCanvasRenderingContext2D, angle: f64) void {
    return self._paint.rotate(angle);
}
pub fn translate(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64) void {
    return self._paint.translate(x, y);
}
pub fn transform(self: *OffscreenCanvasRenderingContext2D, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) void {
    return self._paint.transform(a, b, c, d, e, f);
}
pub fn setTransform(self: *OffscreenCanvasRenderingContext2D, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) void {
    return self._paint.setTransform(a, b, c, d, e, f);
}
pub fn resetTransform(self: *OffscreenCanvasRenderingContext2D) void {
    return self._paint.resetTransform();
}
pub fn clearRect(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    return self._paint.clearRect(x, y, w, h, exec);
}
pub fn fillRect(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    return self._paint.fillRect(x, y, w, h, exec);
}
pub fn strokeRect(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64, exec: *Execution) void {
    return self._paint.strokeRect(x, y, w, h, exec);
}
pub fn beginPath(self: *OffscreenCanvasRenderingContext2D) void {
    return self._paint.beginPath();
}
pub fn closePath(self: *OffscreenCanvasRenderingContext2D) void {
    return self._paint.closePath();
}
pub fn moveTo(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64) void {
    return self._paint.moveTo(x, y);
}
pub fn lineTo(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64) void {
    return self._paint.lineTo(x, y);
}
pub fn quadraticCurveTo(self: *OffscreenCanvasRenderingContext2D, cpx: f64, cpy: f64, x: f64, y: f64) void {
    return self._paint.quadraticCurveTo(cpx, cpy, x, y);
}
pub fn bezierCurveTo(self: *OffscreenCanvasRenderingContext2D, cp1x: f64, cp1y: f64, cp2x: f64, cp2y: f64, x: f64, y: f64) void {
    return self._paint.bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x, y);
}
pub fn arc(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, radius: f64, start_angle: f64, end_angle: f64, counterclockwise_: ?bool) void {
    return self._paint.arc(x, y, radius, start_angle, end_angle, counterclockwise_);
}
pub fn arcTo(self: *OffscreenCanvasRenderingContext2D, x1: f64, y1: f64, x2: f64, y2: f64, radius: f64) void {
    return self._paint.arcTo(x1, y1, x2, y2, radius);
}
pub fn rect(self: *OffscreenCanvasRenderingContext2D, x: f64, y: f64, w: f64, h: f64) void {
    return self._paint.rect(x, y, w, h);
}
pub fn fill(self: *OffscreenCanvasRenderingContext2D, rule: ?[]const u8, exec: *Execution) void {
    return self._paint.fill(rule, exec);
}
pub fn stroke(self: *OffscreenCanvasRenderingContext2D, exec: *Execution) void {
    return self._paint.stroke(exec);
}
pub fn clip(self: *OffscreenCanvasRenderingContext2D, rule: ?[]const u8, exec: *Execution) !void {
    return self._paint.clip(rule, exec);
}
pub fn fillText(self: *OffscreenCanvasRenderingContext2D, text: []const u8, x: f64, y: f64, max_width: ?f64, exec: *Execution) void {
    return self._paint.fillText(text, x, y, max_width, exec);
}
pub fn strokeText(self: *OffscreenCanvasRenderingContext2D, text: []const u8, x: f64, y: f64, max_width: ?f64, exec: *Execution) void {
    return self._paint.strokeText(text, x, y, max_width, exec);
}

pub fn getTextAlign(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.text_align);
}
pub fn setTextAlign(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setTextAlign(value);
}
pub fn getTextBaseline(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.text_baseline);
}
pub fn setTextBaseline(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setTextBaseline(value);
}
pub fn getLineCap(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.line_cap);
}
pub fn setLineCap(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setLineCap(value);
}
pub fn getLineJoin(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.line_join);
}
pub fn setLineJoin(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setLineJoin(value);
}
pub fn getImageSmoothingQuality(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.smoothing_quality);
}
pub fn setImageSmoothingQuality(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setSmoothing(value);
}
pub fn getDirection(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.direction);
}
pub fn setDirection(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setDirection(value);
}
pub fn getFontKerning(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return @tagName(self._paint._state.font_kerning);
}
pub fn setFontKerning(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setFontKerning(value);
}
pub fn getGlobalAlpha(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.global_alpha;
}
pub fn setGlobalAlpha(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setGlobalAlpha(value);
}
pub fn getLineWidth(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.line_width;
}
pub fn setLineWidth(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setLineWidth(value);
}
pub fn getMiterLimit(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.miter_limit;
}
pub fn setMiterLimit(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setMiterLimit(value);
}
pub fn getLineDashOffset(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.line_dash_offset;
}
pub fn setLineDashOffset(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setLineDashOffset(value);
}
pub fn getShadowBlur(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.shadow_blur;
}
pub fn setShadowBlur(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setShadowBlur(value);
}
pub fn getShadowOffsetX(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.shadow_offset_x;
}
pub fn setShadowOffsetX(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setShadowOffset(.x, value);
}
pub fn getShadowOffsetY(self: *const OffscreenCanvasRenderingContext2D) f64 {
    return self._paint._state.shadow_offset_y;
}
pub fn setShadowOffsetY(self: *OffscreenCanvasRenderingContext2D, value: f64) void {
    self._paint._state.setShadowOffset(.y, value);
}
pub fn getImageSmoothingEnabled(self: *const OffscreenCanvasRenderingContext2D) bool {
    return self._paint._state.image_smoothing;
}
pub fn setImageSmoothingEnabled(self: *OffscreenCanvasRenderingContext2D, value: bool) void {
    self._paint._state.image_smoothing = value;
}
pub fn getComposite(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.composite();
}
pub fn setComposite(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setComposite(value);
}
pub fn getFilter(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.filterValue();
}
pub fn setFilter(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setFilter(value);
}
pub fn getLetterSpacing(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.letterSpacing();
}
pub fn setLetterSpacing(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setLetterSpacing(value);
}
pub fn getWordSpacing(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.wordSpacing();
}
pub fn setWordSpacing(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setWordSpacing(value);
}
pub fn getShadowColor(self: *const OffscreenCanvasRenderingContext2D) []const u8 {
    return self._paint._state.shadowColor();
}
pub fn setShadowColor(self: *OffscreenCanvasRenderingContext2D, value: []const u8) void {
    self._paint._state.setShadowColor(value);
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
    pub const roundRect = bridge.function(OffscreenCanvasRenderingContext2D.roundRect, .{});
    pub const ellipse = bridge.function(OffscreenCanvasRenderingContext2D.ellipse, .{});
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

    pub const canvas = bridge.accessor(OffscreenCanvasRenderingContext2D.getCanvas, null, .{});
    pub const fillStyle = bridge.accessor(OffscreenCanvasRenderingContext2D.getFillStyle, OffscreenCanvasRenderingContext2D.setFillStyle, .{});
    pub const createImageData = bridge.function(OffscreenCanvasRenderingContext2D.createImageData, .{});

    pub const putImageData = bridge.function(OffscreenCanvasRenderingContext2D.putImageData, .{});
    pub const getImageData = bridge.function(OffscreenCanvasRenderingContext2D.getImageData, .{});
    pub const save = bridge.function(OffscreenCanvasRenderingContext2D.save, .{});
    pub const restore = bridge.function(OffscreenCanvasRenderingContext2D.restore, .{});
    pub const scale = bridge.function(OffscreenCanvasRenderingContext2D.scale, .{});
    pub const rotate = bridge.function(OffscreenCanvasRenderingContext2D.rotate, .{});
    pub const translate = bridge.function(OffscreenCanvasRenderingContext2D.translate, .{});
    pub const transform = bridge.function(OffscreenCanvasRenderingContext2D.transform, .{});
    pub const setTransform = bridge.function(OffscreenCanvasRenderingContext2D.setTransform, .{});
    pub const resetTransform = bridge.function(OffscreenCanvasRenderingContext2D.resetTransform, .{});
    pub const clearRect = bridge.function(OffscreenCanvasRenderingContext2D.clearRect, .{});
    pub const fillRect = bridge.function(OffscreenCanvasRenderingContext2D.fillRect, .{});
    pub const strokeRect = bridge.function(OffscreenCanvasRenderingContext2D.strokeRect, .{});
    pub const beginPath = bridge.function(OffscreenCanvasRenderingContext2D.beginPath, .{});
    pub const closePath = bridge.function(OffscreenCanvasRenderingContext2D.closePath, .{});
    pub const moveTo = bridge.function(OffscreenCanvasRenderingContext2D.moveTo, .{});
    pub const lineTo = bridge.function(OffscreenCanvasRenderingContext2D.lineTo, .{});
    pub const quadraticCurveTo = bridge.function(OffscreenCanvasRenderingContext2D.quadraticCurveTo, .{});
    pub const bezierCurveTo = bridge.function(OffscreenCanvasRenderingContext2D.bezierCurveTo, .{});
    pub const arc = bridge.function(OffscreenCanvasRenderingContext2D.arc, .{});
    pub const arcTo = bridge.function(OffscreenCanvasRenderingContext2D.arcTo, .{});
    pub const rect = bridge.function(OffscreenCanvasRenderingContext2D.rect, .{});
    pub const fill = bridge.function(OffscreenCanvasRenderingContext2D.fill, .{});
    pub const stroke = bridge.function(OffscreenCanvasRenderingContext2D.stroke, .{});
    pub const clip = bridge.function(OffscreenCanvasRenderingContext2D.clip, .{});
    pub const fillText = bridge.function(OffscreenCanvasRenderingContext2D.fillText, .{});
    pub const strokeText = bridge.function(OffscreenCanvasRenderingContext2D.strokeText, .{});
};
