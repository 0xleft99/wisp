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

//! State and behaviour shared by the on-screen and offscreen 2D contexts.

const std = @import("std");

const js = @import("../../js/js.zig");
const color = @import("../../color.zig");
const text_measure = @import("../../text_measure.zig");
const TextMetrics = @import("TextMetrics.zig");
const CanvasGradient = @import("CanvasGradient.zig");
const CanvasPattern = @import("CanvasPattern.zig");

const Execution = js.Execution;

pub const default_font = "10px sans-serif";

// Chart libraries flip font and dash per label per animation frame, so these
// are stored inline: a page-arena copy per change never comes back. Only a
// value that doesn't fit falls back to the arena. 256 covers the long
// framework font stacks (Bootstrap's is ~200 bytes); 8 covers any real dash
// pattern after the odd-count doubling.
const font_capacity = 256;
const dash_capacity = 8;

/// What fillStyle/strokeStyle hold. Gradients and patterns are never painted,
/// but they round-trip so a script that assigns one reads it back.
pub const Style = union(enum) {
    color: color.RGBA,
    gradient: *CanvasGradient,
    pattern: *CanvasPattern,
};

/// Pointer fields first: the bridge probes them for an exact match before
/// falling back to string coercion.
pub const StyleInput = union(enum) {
    gradient: *CanvasGradient,
    pattern: *CanvasPattern,
    color: []const u8,
};

pub const StyleOutput = union(enum) {
    color: []const u8,
    gradient: *CanvasGradient,
    pattern: *CanvasPattern,
};

pub const TextAlign = enum { start, end, left, right, center };
pub const TextBaseline = enum { top, hanging, middle, alphabetic, ideographic, bottom };
pub const LineCap = enum { butt, round, square };
pub const LineJoin = enum { miter, round, bevel };
pub const Smoothing = enum { low, medium, high };
pub const Direction = enum { ltr, rtl, inherit };
pub const FontKerning = enum { auto, normal, none };

fn spacingOk(value: []const u8) bool {
    if (std.mem.eql(u8, value, "normal")) return true;
    if (value.len == 0 or value.len > 24) return false;
    const unit = if (std.mem.endsWith(u8, value, "px")) "px" else if (std.mem.endsWith(u8, value, "em")) "em" else return false;
    const number = std.fmt.parseFloat(f64, value[0 .. value.len - unit.len]) catch return false;
    return !std.math.isNan(number) and !std.math.isInf(number);
}

fn keyword(comptime T: type, value: []const u8) ?T {
    inline for (std.meta.fields(T)) |field| {
        if (std.mem.eql(u8, value, field.name)) return @field(T, field.name);
    }
    return null;
}

const composite_ops = [_][]const u8{
    "source-over",      "source-in",      "source-out",      "source-atop",
    "destination-over", "destination-in", "destination-out", "destination-atop",
    "lighter",          "copy",           "xor",             "multiply",
    "screen",           "overlay",        "darken",          "lighten",
    "color-dodge",      "color-burn",     "hard-light",      "soft-light",
    "difference",       "exclusion",      "hue",             "saturation",
    "color",            "luminosity",
};

pub const State = struct {
    fill_style: Style = .{ .color = color.RGBA.Named.black },
    stroke_style: Style = .{ .color = color.RGBA.Named.black },

    font_size: f64 = 10,
    font_buf: [font_capacity]u8 = default_font.* ++ [_]u8{0} ** (font_capacity - default_font.len),
    font_len: u16 = default_font.len,
    font_overflow: ?[]const u8 = null,

    dash_buf: [dash_capacity]f64 = undefined,
    dash_len: u8 = 0,
    dash_overflow: ?[]const f64 = null,

    // Chrome exposes these as native getters. A data property has no
    // `function get name() { [native code] }` for the challenge to hash.
    text_align: TextAlign = .start,
    text_baseline: TextBaseline = .alphabetic,
    line_cap: LineCap = .butt,
    line_join: LineJoin = .miter,
    smoothing_quality: Smoothing = .low,
    direction: Direction = .ltr,
    font_kerning: FontKerning = .auto,
    global_alpha: f64 = 1,
    line_width: f64 = 1,
    miter_limit: f64 = 10,
    line_dash_offset: f64 = 0,
    shadow_blur: f64 = 0,
    shadow_offset_x: f64 = 0,
    shadow_offset_y: f64 = 0,
    image_smoothing: bool = true,
    composite_buf: [32]u8 = "source-over".* ++ [_]u8{0} ** (32 - "source-over".len),
    composite_len: u8 = "source-over".len,
    filter_buf: [48]u8 = "none".* ++ [_]u8{0} ** (48 - "none".len),
    filter_len: u8 = "none".len,
    letter_buf: [24]u8 = "0px".* ++ [_]u8{0} ** (24 - "0px".len),
    letter_len: u8 = "0px".len,
    word_buf: [24]u8 = "0px".* ++ [_]u8{0} ** (24 - "0px".len),
    word_len: u8 = "0px".len,
    shadow_buf: [40]u8 = "rgba(0, 0, 0, 0)".* ++ [_]u8{0} ** (40 - "rgba(0, 0, 0, 0)".len),
    shadow_len: u8 = "rgba(0, 0, 0, 0)".len,

    pub fn font(self: *const State) []const u8 {
        return self.font_overflow orelse self.font_buf[0..self.font_len];
    }

    /// Invalid font strings are ignored, per the spec.
    pub fn setFont(self: *State, value: []const u8, exec: *const Execution) !void {
        if (std.mem.eql(u8, value, self.font())) return;
        const size = parseFontSize(value) orelse return;
        if (value.len <= font_capacity) {
            @memcpy(self.font_buf[0..value.len], value);
            self.font_len = @intCast(value.len);
            self.font_overflow = null;
        } else {
            self.font_overflow = try exec.arena.dupe(u8, value);
        }
        self.font_size = size;
    }

    pub fn measureText(self: *const State, text: []const u8, exec: *const Execution) !*TextMetrics {
        return TextMetrics.init(text_measure.widthForFamily(text, self.font_size, self.font()), self.font_size, exec);
    }

    pub fn lineDash(self: *const State) []const f64 {
        return self.dash_overflow orelse self.dash_buf[0..self.dash_len];
    }

    /// Negative or non-finite segments leave the list unchanged; an odd count
    /// is repeated, per the spec.
    pub fn setLineDash(self: *State, segments: []const f64, exec: *const Execution) !void {
        for (segments) |s| {
            if (!(s >= 0) or std.math.isInf(s)) return;
        }
        if (std.mem.eql(f64, segments, self.lineDash())) return;
        const repeat: usize = if (segments.len % 2 == 0) 1 else 2;
        const len = segments.len * repeat;
        if (len <= dash_capacity) {
            for (0..repeat) |i| @memcpy(self.dash_buf[i * segments.len ..][0..segments.len], segments);
            self.dash_len = @intCast(len);
            self.dash_overflow = null;
            return;
        }
        const dash = try exec.arena.alloc(f64, len);
        for (0..repeat) |i| @memcpy(dash[i * segments.len ..][0..segments.len], segments);
        self.dash_overflow = dash;
    }

    pub fn setStyle(self: *State, comptime field: enum { fill, stroke }, value: StyleInput) void {
        const style: *Style = if (field == .fill) &self.fill_style else &self.stroke_style;
        switch (value) {
            .gradient => |g| style.* = .{ .gradient = g },
            .pattern => |p| style.* = .{ .pattern = p },
            .color => |c| {
                // An unparseable color keeps the current style, per the spec.
                // Parsed into a local on purpose: assigning the literal
                // straight through `style` writes the tag before the payload,
                // so an early return from inside it leaves a `.color` with
                // no colour.
                const parsed = color.RGBA.parse(c) catch return;
                style.* = .{ .color = parsed };
            },
        }
    }

    pub fn composite(self: *const State) []const u8 {
        return self.composite_buf[0..self.composite_len];
    }
    pub fn setComposite(self: *State, value: []const u8) void {
        for (composite_ops) |op| {
            if (std.mem.eql(u8, value, op)) {
                self.store(self.composite_buf[0..], &self.composite_len, op);
                return;
            }
        }
    }
    pub fn filterValue(self: *const State) []const u8 {
        return self.filter_buf[0..self.filter_len];
    }
    pub fn setFilter(self: *State, value: []const u8) void {
        if (value.len == 0 or value.len > self.filter_buf.len) return;
        self.store(self.filter_buf[0..], &self.filter_len, value);
    }
    pub fn letterSpacing(self: *const State) []const u8 {
        return self.letter_buf[0..self.letter_len];
    }
    pub fn setLetterSpacing(self: *State, value: []const u8) void {
        if (!spacingOk(value) or value.len > self.letter_buf.len) return;
        self.store(self.letter_buf[0..], &self.letter_len, value);
    }
    pub fn wordSpacing(self: *const State) []const u8 {
        return self.word_buf[0..self.word_len];
    }
    pub fn setWordSpacing(self: *State, value: []const u8) void {
        if (!spacingOk(value) or value.len > self.word_buf.len) return;
        self.store(self.word_buf[0..], &self.word_len, value);
    }
    pub fn shadowColor(self: *const State) []const u8 {
        return self.shadow_buf[0..self.shadow_len];
    }
    pub fn setShadowColor(self: *State, value: []const u8) void {
        if (value.len == 0 or value.len > self.shadow_buf.len) return;
        if (color.RGBA.parse(value)) |_| {} else |_| {
            if (!std.mem.startsWith(u8, value, "rgb") and !std.mem.startsWith(u8, value, "hsl")) return;
        }
        self.store(self.shadow_buf[0..], &self.shadow_len, value);
    }
    pub fn setTextAlign(self: *State, value: []const u8) void {
        if (keyword(TextAlign, value)) |parsed| self.text_align = parsed;
    }
    pub fn setTextBaseline(self: *State, value: []const u8) void {
        if (keyword(TextBaseline, value)) |parsed| self.text_baseline = parsed;
    }
    pub fn setLineCap(self: *State, value: []const u8) void {
        if (keyword(LineCap, value)) |parsed| self.line_cap = parsed;
    }
    pub fn setLineJoin(self: *State, value: []const u8) void {
        if (keyword(LineJoin, value)) |parsed| self.line_join = parsed;
    }
    pub fn setSmoothing(self: *State, value: []const u8) void {
        if (keyword(Smoothing, value)) |parsed| self.smoothing_quality = parsed;
    }
    pub fn setDirection(self: *State, value: []const u8) void {
        if (keyword(Direction, value)) |parsed| self.direction = parsed;
    }
    pub fn setFontKerning(self: *State, value: []const u8) void {
        if (keyword(FontKerning, value)) |parsed| self.font_kerning = parsed;
    }
    pub fn setGlobalAlpha(self: *State, value: f64) void {
        if (std.math.isNan(value) or value < 0 or value > 1) return;
        self.global_alpha = value;
    }
    pub fn setLineWidth(self: *State, value: f64) void {
        if (!(value > 0) or std.math.isInf(value)) return;
        self.line_width = value;
    }
    pub fn setMiterLimit(self: *State, value: f64) void {
        if (!(value > 0) or std.math.isInf(value)) return;
        self.miter_limit = value;
    }
    pub fn setLineDashOffset(self: *State, value: f64) void {
        if (std.math.isNan(value) or std.math.isInf(value)) return;
        self.line_dash_offset = value;
    }
    pub fn setShadowBlur(self: *State, value: f64) void {
        if (std.math.isNan(value) or value < 0 or std.math.isInf(value)) return;
        self.shadow_blur = value;
    }
    pub fn setShadowOffset(self: *State, comptime axis: enum { x, y }, value: f64) void {
        if (std.math.isNan(value) or std.math.isInf(value)) return;
        if (axis == .x) self.shadow_offset_x = value else self.shadow_offset_y = value;
    }

    fn store(_: *State, buf: []u8, len: *u8, value: []const u8) void {
        @memcpy(buf[0..value.len], value);
        len.* = @intCast(value.len);
    }

    pub fn textBaselineShift(self: *const State) f64 {
        // `top` puts the em-box top at y. Arial's ascender is about this
        // fraction of the font size above the alphabetic baseline.
        const ascent = self.font_size * 0.905;
        return switch (self.text_baseline) {
            .top, .hanging => ascent,
            .middle => ascent * 0.5,
            .bottom, .ideographic => -self.font_size * 0.21,
            .alphabetic => 0,
        };
    }

    pub fn getStyle(self: *const State, comptime field: enum { fill, stroke }, exec: *const Execution) !StyleOutput {
        const style = if (field == .fill) self.fill_style else self.stroke_style;
        switch (style) {
            .gradient => |g| return .{ .gradient = g },
            .pattern => |p| return .{ .pattern = p },
            .color => |c| {
                var w = std.Io.Writer.Allocating.init(exec.local_arena);
                try c.format(&w.writer);
                return .{ .color = w.written() };
            },
        }
    }
};

/// The size in px out of a CSS font shorthand, or null when there is none.
fn parseFontSize(font: []const u8) ?f64 {
    var it = std.mem.tokenizeAny(u8, font, " \t\n\r");
    while (it.next()) |raw| {
        // "16px/1.5" carries a line-height.
        const token = raw[0 .. std.mem.indexOfScalar(u8, raw, '/') orelse raw.len];
        const units = [_]struct { suffix: []const u8, px: f64 }{
            .{ .suffix = "px", .px = 1 },
            .{ .suffix = "pt", .px = 4.0 / 3.0 },
            .{ .suffix = "rem", .px = 16 },
            .{ .suffix = "em", .px = 16 },
            .{ .suffix = "%", .px = 0.16 },
        };
        for (units) |unit| {
            if (!std.ascii.endsWithIgnoreCase(token, unit.suffix)) continue;
            const number = std.fmt.parseFloat(f64, token[0 .. token.len - unit.suffix.len]) catch continue;
            if (number < 0 or std.math.isInf(number) or std.math.isNan(number)) return null;
            return number * unit.px;
        }
    }
    return null;
}

const testing = std.testing;
test "context2d: parseFontSize" {
    try testing.expectEqual(10, parseFontSize("10px sans-serif").?);
    try testing.expectEqual(20, parseFontSize("italic bold 20px/1.5 Arial, sans-serif").?);
    try testing.expectEqual(16, parseFontSize("12pt serif").?);
    try testing.expectEqual(24, parseFontSize("1.5em serif").?);
    try testing.expectEqual(null, parseFontSize("bold serif"));
    try testing.expectEqual(null, parseFontSize(""));
}
