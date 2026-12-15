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

//! Media-query evaluator for inline `<style>` @media rules and
//! `window.matchMedia()`. Deliberately narrow scope: external
//! `<link rel="stylesheet">` fetch is not implemented and not in scope here.
//!
//! Spec subset (Media Queries Level 4 §3) sufficient for the responsive
//! patterns observed in agentic-AI / scraping targets:
//!   - Media types: `all`, `screen`, `print`, `speech`, `tv`
//!   - Features: `width` / `min-width` / `max-width`,
//!               `height` / `min-height` / `max-height`,
//!               `device-width` / `min-device-width` / `max-device-width`,
//!               `device-height` / `min-device-height` / `max-device-height`,
//!               `orientation` (portrait | landscape).
//!   - Length values: `<int>px`, `<int>em` (1em = 16px), `<int>rem`,
//!     and bare `0`.
//!   - Operators: `,` (OR), `and`, `not`, `only`.
//!
//! Per spec, any unrecognized media type, unsupported feature, or malformed
//! value evaluates the containing query to `false`. The remaining
//! comma-separated branches are still evaluated independently.
//!
//! See lightpanda-io/browser#2363 sibling and the surrounding discussion
//! around C10 (inline-only narrow scope, no external CSS fetch).

const std = @import("std");

const Viewport = @import("../Viewport.zig");
const display = @import("../display.zig");

/// Returns true if `query` matches the given viewport. Comma-separated
/// queries are evaluated independently and combined with OR.
pub fn matches(query: []const u8, viewport: Viewport) bool {
    // Reject any input with an unbalanced `/* ...` before parsing. Every
    // downstream scanner is comment-aware but only on the assumption that
    // each comment is closed; an unterminated one would otherwise silently
    // swallow the rest of the input and could flip a partially-parsed query
    // to `true`.
    if (hasUnterminatedComment(query)) return false;

    var rest = trimWsAndComments(query);
    if (rest.len == 0) return false;

    while (rest.len > 0) {
        const cut = nextTopLevelComma(rest);
        const piece = trimWsAndComments(rest[0..cut]);
        if (piece.len > 0 and matchesSingle(piece, viewport)) return true;
        if (cut == rest.len) break;
        rest = rest[cut + 1 ..];
    }
    return false;
}

/// Returns true if `s` contains an opening `/*` without a matching `*/`.
/// Called once at the top of `matches`; lets every other scanner trust that
/// comments are balanced.
fn hasUnterminatedComment(s: []const u8) bool {
    var i: usize = 0;
    while (i + 1 < s.len) {
        if (s[i] == '/' and s[i + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, i + 2, "*/") orelse return true;
            i = close + 2;
            continue;
        }
        i += 1;
    }
    return false;
}

/// Advance `i` past any whitespace and `/* ... */` comments. Assumes
/// comments are balanced (see `hasUnterminatedComment`); an unterminated
/// comment encountered defensively returns `s.len` so the caller breaks out.
fn skipWsAndComments(s: []const u8, start: usize) usize {
    var i = start;
    while (i < s.len) {
        if (std.ascii.isWhitespace(s[i])) {
            i += 1;
        } else if (i + 1 < s.len and s[i] == '/' and s[i + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, i + 2, "*/") orelse return s.len;
            i = close + 2;
        } else break;
    }
    return i;
}

/// Strip leading and trailing whitespace and `/* ... */` comments from `s`.
/// Interior trivia is preserved; token-by-token scanners skip it as they go.
fn trimWsAndComments(s: []const u8) []const u8 {
    var start: usize = 0;
    var end: usize = s.len;
    while (start < end) {
        if (std.ascii.isWhitespace(s[start])) {
            start += 1;
        } else if (start + 1 < end and s[start] == '/' and s[start + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, start + 2, "*/") orelse return s[start..end];
            start = close + 2;
        } else break;
    }
    while (end > start) {
        if (std.ascii.isWhitespace(s[end - 1])) {
            end -= 1;
        } else if (end >= start + 2 and s[end - 1] == '/' and s[end - 2] == '*') {
            const open_rel = std.mem.lastIndexOf(u8, s[start .. end - 2], "/*") orelse return s[start..end];
            end = start + open_rel;
        } else break;
    }
    return s[start..end];
}

/// First occurrence of `needle` in `s` that is not inside a `/* ... */`
/// comment. Comments are assumed balanced (see `hasUnterminatedComment`).
fn indexOfScalarSkippingComments(s: []const u8, needle: u8) ?usize {
    var i: usize = 0;
    while (i < s.len) {
        if (i + 1 < s.len and s[i] == '/' and s[i + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, i + 2, "*/") orelse return null;
            i = close + 2;
            continue;
        }
        if (s[i] == needle) return i;
        i += 1;
    }
    return null;
}

fn nextTopLevelComma(s: []const u8) usize {
    var depth: usize = 0;
    var i: usize = 0;
    while (i < s.len) {
        if (i + 1 < s.len and s[i] == '/' and s[i + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, i + 2, "*/") orelse return s.len;
            i = close + 2;
            continue;
        }
        switch (s[i]) {
            '(' => depth += 1,
            ')' => if (depth > 0) {
                depth -= 1;
            },
            ',' => if (depth == 0) return i,
            else => {},
        }
        i += 1;
    }
    return s.len;
}

const MediaType = enum { all, screen, print, speech, tv };

fn parseMediaType(word: []const u8) ?MediaType {
    if (std.mem.eql(u8, word, "all")) return .all;
    if (std.mem.eql(u8, word, "screen")) return .screen;
    if (std.mem.eql(u8, word, "print")) return .print;
    if (std.mem.eql(u8, word, "speech")) return .speech;
    if (std.mem.eql(u8, word, "tv")) return .tv;
    return null;
}

fn matchesSingle(query: []const u8, viewport: Viewport) bool {
    var negate = false;
    var type_set: ?MediaType = null;
    var features_match = true;
    var saw_token = false;

    var i: usize = 0;
    while (i < query.len) {
        i = skipWsAndComments(query, i);
        if (i >= query.len) break;

        if (query[i] == '(') {
            const end = findClosingParen(query, i) orelse return false;
            const inner = query[i + 1 .. end];
            if (!evalFeature(inner, viewport)) features_match = false;
            saw_token = true;
            i = end + 1;
            continue;
        }

        const start = i;
        while (i < query.len and isIdentChar(query[i])) {
            i += 1;
        }

        const len = i - start;
        if (len < 2 or len > 16) {
            return false;
        }

        var word_buf: [16]u8 = undefined;
        const word = std.ascii.lowerString(&word_buf, query[start..i]);

        saw_token = true;
        if (std.mem.eql(u8, word, "not")) {
            negate = true;
        } else if (std.mem.eql(u8, word, "only")) {
            // 'only' is a hint to legacy parsers — treat as a no-op qualifier.
        } else if (std.mem.eql(u8, word, "and")) {
            // separator between media-type and feature, or between features.
        } else if (parseMediaType(word)) |t| {
            type_set = t;
        } else {
            // Unknown ident in media-type position: per spec the whole query
            // is treated as a non-matching type.
            return false;
        }
    }

    if (!saw_token) {
        return false;
    }

    const type_matches = if (type_set) |t|
        switch (t) {
            .all, .screen => true,
            .print, .speech, .tv => false,
        }
    else
        true;

    const result = type_matches and features_match;
    return if (negate) !result else result;
}

fn findClosingParen(s: []const u8, open: usize) ?usize {
    std.debug.assert(s[open] == '(');
    var depth: usize = 1;
    var i = open + 1;
    while (i < s.len) {
        if (i + 1 < s.len and s[i] == '/' and s[i + 1] == '*') {
            const close = std.mem.indexOfPos(u8, s, i + 2, "*/") orelse return null;
            i = close + 2;
            continue;
        }
        if (s[i] == '(') {
            depth += 1;
        } else if (s[i] == ')') {
            depth -= 1;
            if (depth == 0) return i;
        }
        i += 1;
    }
    return null;
}

fn isIdentChar(c: u8) bool {
    return std.ascii.isAlphanumeric(c) or c == '-' or c == '_';
}

fn evalFeature(text: []const u8, viewport: Viewport) bool {
    const trimmed = trimWsAndComments(text);
    if (trimmed.len == 0) return false;

    if (indexOfScalarSkippingComments(trimmed, ':')) |colon| {
        const name = trimWsAndComments(trimmed[0..colon]);
        const value = trimWsAndComments(trimmed[colon + 1 ..]);
        return evalNameValue(name, value, viewport);
    }

    if (std.mem.indexOfAny(u8, trimmed, "<>=") != null) return interval(trimmed, viewport);
    return evalBoolean(trimmed, viewport);
}

const max_feature_name_len = 24;

/// Screen size for `device-*`. A fingerprint that sets the monitor wins;
/// otherwise the virtual display (1920×1080) stays, so a page box of 953
/// does not become the device height.
fn devicePx(width: bool) u32 {
    if (@import("../fingerprint.zig").get()) |snap| {
        if (width) {
            if (snap.u32Val(.screen_width)) |w| return w;
        } else if (snap.u32Val(.screen_height)) |h| return h;
    }
    return if (width) display.screen_width else display.screen_height;
}

const Metric = enum { width, height, resolution, aspect_ratio, device_width, device_height };
fn metric(raw: []const u8) ?Metric {
    const key = trimWsAndComments(raw);
    if (std.ascii.eqlIgnoreCase(key, "width")) return .width;
    if (std.ascii.eqlIgnoreCase(key, "height")) return .height;
    if (std.ascii.eqlIgnoreCase(key, "device-width")) return .device_width;
    if (std.ascii.eqlIgnoreCase(key, "device-height")) return .device_height;
    if (std.ascii.eqlIgnoreCase(key, "resolution")) return .resolution;
    if (std.ascii.eqlIgnoreCase(key, "aspect-ratio")) return .aspect_ratio;
    return null;
}

fn actual(kind: Metric, viewport: Viewport) f64 {
    return switch (kind) {
        .width => @floatFromInt(viewport.width),
        .height => @floatFromInt(viewport.height),
        .device_width => @floatFromInt(devicePx(true)),
        .device_height => @floatFromInt(devicePx(false)),
        .resolution => viewport.scale,
        .aspect_ratio => @as(f64, @floatFromInt(viewport.width)) / @as(f64, @floatFromInt(@max(1, viewport.height))),
    };
}

fn quantity(kind: Metric, raw: []const u8, viewport: Viewport) ?f64 {
    const v = trimWsAndComments(raw);
    if (kind == .resolution) return parseResolutionDppx(v);
    if (kind == .aspect_ratio) {
        const cut = std.mem.indexOfScalar(u8, v, '/') orelse return std.fmt.parseFloat(f64, v) catch null;
        const numerator = std.fmt.parseFloat(f64, trimWsAndComments(v[0..cut])) catch return null;
        const denominator = std.fmt.parseFloat(f64, trimWsAndComments(v[cut + 1 ..])) catch return null;
        if (numerator < 0 or denominator <= 0 or !std.math.isFinite(numerator) or !std.math.isFinite(denominator)) return null;
        return numerator / denominator;
    }
    var i: usize = if (v.len > 0 and (v[0] == '+' or v[0] == '-')) 1 else 0;
    while (i < v.len and (std.ascii.isDigit(v[i]) or v[i] == '.')) i += 1;
    const n = std.fmt.parseFloat(f64, v[0..i]) catch return null;
    if (!std.math.isFinite(n)) return null;
    const suffix = v[i..];
    if (suffix.len == 0 and n == 0) return 0;
    const w: f64 = @floatFromInt(viewport.width);
    const h: f64 = @floatFromInt(viewport.height);
    const units = [_]struct { []const u8, f64 }{
        .{ "px", 1 },       .{ "em", 16 },      .{ "rem", 16 },                .{ "in", 96 },                 .{ "cm", 96.0 / 2.54 }, .{ "mm", 96.0 / 25.4 }, .{ "pt", 96.0 / 72.0 }, .{ "pc", 16 }, .{ "q", 96.0 / 101.6 },
        .{ "vw", w / 100 }, .{ "vh", h / 100 }, .{ "vmin", @min(w, h) / 100 }, .{ "vmax", @max(w, h) / 100 },
    };
    for (units) |unit| if (std.ascii.eqlIgnoreCase(suffix, unit[0])) return n * unit[1];
    return null;
}

fn compare(a: f64, op: []const u8, b: f64) bool {
    if (!std.math.isFinite(a) or !std.math.isFinite(b)) return false;
    if (std.mem.eql(u8, op, "=")) return std.math.approxEqAbs(f64, a, b, 0.00001);
    if (std.mem.eql(u8, op, "<")) return a < b;
    if (std.mem.eql(u8, op, ">")) return a > b;
    if (std.mem.eql(u8, op, "<=")) return a <= b;
    if (std.mem.eql(u8, op, ">=")) return a >= b;
    return false;
}

fn interval(text: []const u8, viewport: Viewport) bool {
    const start = std.mem.indexOfAny(u8, text, "<>=") orelse return false;
    const end = start + 1 + @as(usize, @intFromBool(start + 1 < text.len and text[start + 1] == '='));
    const first_op = text[start..end];
    const left = text[0..start];
    const rest = text[end..];
    if (std.mem.indexOfAny(u8, rest, "<>=")) |second| {
        const last = second + 1 + @as(usize, @intFromBool(second + 1 < rest.len and rest[second + 1] == '='));
        const second_op = rest[second..last];
        if (first_op[0] == '=' or first_op[0] != second_op[0]) return false;
        const kind = metric(rest[0..second]) orelse return false;
        const middle = actual(kind, viewport);
        return compare(quantity(kind, left, viewport) orelse return false, first_op, middle) and
            compare(middle, second_op, quantity(kind, rest[last..], viewport) orelse return false);
    }
    if (metric(left)) |kind| return compare(actual(kind, viewport), first_op, quantity(kind, rest, viewport) orelse return false);
    const kind = metric(rest) orelse return false;
    return compare(quantity(kind, left, viewport) orelse return false, first_op, actual(kind, viewport));
}

/// Boolean `(device-width)` still falls through to the viewport feature of
/// the same axis. Both are non-zero, so the boolean result matches.
fn stripDevice(lname: []const u8) []const u8 {
    if (std.mem.eql(u8, lname, "device-width")) return "width";
    if (std.mem.eql(u8, lname, "min-device-width")) return "min-width";
    if (std.mem.eql(u8, lname, "max-device-width")) return "max-width";
    if (std.mem.eql(u8, lname, "device-height")) return "height";
    if (std.mem.eql(u8, lname, "min-device-height")) return "min-height";
    if (std.mem.eql(u8, lname, "max-device-height")) return "max-height";
    return lname;
}

fn evalNameValue(name: []const u8, value: []const u8, viewport: Viewport) bool {
    if (name.len > max_feature_name_len) {
        return false;
    }

    var buf: [max_feature_name_len]u8 = undefined;
    const lowered = std.ascii.lowerString(&buf, name);
    const minimum = std.mem.startsWith(u8, lowered, "min-");
    const maximum = std.mem.startsWith(u8, lowered, "max-");
    const lname = if (minimum or maximum) lowered[4..] else lowered;
    if (metric(lname)) |kind| {
        const v = quantity(kind, value, viewport) orelse return false;
        return compare(actual(kind, viewport), if (minimum) ">=" else if (maximum) "<=" else "=", v);
    }
    if (minimum or maximum) return false;
    if (std.mem.eql(u8, lname, "orientation")) {
        if (std.ascii.eqlIgnoreCase(value, "landscape")) return viewport.width > viewport.height;
        if (std.ascii.eqlIgnoreCase(value, "portrait")) return viewport.height >= viewport.width;
        return false;
    }
    // Desktop Chrome keeps the mouse as the primary pointer. A touchscreen
    // (maxTouchPoints > 0) is a second device, so any-pointer:coarse and
    // any-hover:none match too. A mobile profile is coarse-only.
    const devices = inputDevices();
    if (std.mem.eql(u8, lname, "hover") or std.mem.eql(u8, lname, "any-hover")) {
        return matchesHover(lname, value, devices);
    }
    if (std.mem.eql(u8, lname, "pointer") or std.mem.eql(u8, lname, "any-pointer")) {
        return matchesPointer(lname, value, devices);
    }
    if (std.mem.eql(u8, lname, "prefers-color-scheme")) {
        return std.ascii.eqlIgnoreCase(value, "light");
    }
    if (std.mem.eql(u8, lname, "prefers-reduced-motion")) {
        return std.ascii.eqlIgnoreCase(value, "no-preference");
    }
    if (std.mem.eql(u8, lname, "update")) {
        return std.ascii.eqlIgnoreCase(value, "fast");
    }
    if (std.mem.eql(u8, lname, "color")) {
        const bits = std.fmt.parseInt(u32, value, 10) catch return false;
        return bits == 8;
    }
    if (std.mem.eql(u8, lname, "color-gamut")) {
        return std.ascii.eqlIgnoreCase(value, "srgb");
    }
    if (std.mem.eql(u8, lname, "display-mode")) {
        return std.ascii.eqlIgnoreCase(value, "browser");
    }
    if (std.mem.eql(u8, lname, "prefers-contrast")) {
        return std.ascii.eqlIgnoreCase(value, "no-preference");
    }
    if (std.mem.eql(u8, lname, "forced-colors")) {
        return std.ascii.eqlIgnoreCase(value, "none");
    }
    if (std.mem.eql(u8, lname, "inverted-colors")) {
        return std.ascii.eqlIgnoreCase(value, "none");
    }
    if (std.mem.eql(u8, lname, "scripting")) {
        return std.ascii.eqlIgnoreCase(value, "enabled");
    }
    if (std.mem.eql(u8, lname, "dynamic-range") or std.mem.eql(u8, lname, "video-dynamic-range")) {
        return std.ascii.eqlIgnoreCase(value, "standard");
    }
    if (std.mem.eql(u8, lname, "overflow-block") or std.mem.eql(u8, lname, "overflow-inline")) {
        return std.ascii.eqlIgnoreCase(value, "scroll");
    }
    if (std.mem.eql(u8, lname, "device-pixel-ratio")) {
        const n = std.fmt.parseFloat(f64, std.mem.trim(u8, value, &std.ascii.whitespace)) catch return false;
        return std.math.approxEqAbs(f64, n, @floatCast(viewport.scale), 0.01);
    }
    return false;
}

const InputDevices = struct {
    mobile: bool,
    touch: bool,
};

fn inputDevices() InputDevices {
    const snap = @import("../fingerprint.zig").get() orelse return .{ .mobile = false, .touch = false };
    const touch = if (snap.u32Val(.max_touch_points)) |n| n > 0 else false;
    const mobile = snap.boolVal(.mobile) orelse false;
    return .{ .mobile = mobile, .touch = touch or mobile };
}

fn matchesPointer(lname: []const u8, value: []const u8, devices: InputDevices) bool {
    const any = std.mem.eql(u8, lname, "any-pointer");
    if (std.ascii.eqlIgnoreCase(value, "fine")) return !devices.mobile;
    if (std.ascii.eqlIgnoreCase(value, "coarse")) {
        if (any) return devices.touch;
        return devices.mobile;
    }
    return false;
}

fn matchesHover(lname: []const u8, value: []const u8, devices: InputDevices) bool {
    const any = std.mem.eql(u8, lname, "any-hover");
    if (std.ascii.eqlIgnoreCase(value, "hover")) return !devices.mobile;
    if (std.ascii.eqlIgnoreCase(value, "none")) {
        if (any) return devices.touch;
        return devices.mobile;
    }
    return false;
}

fn evalBoolean(name: []const u8, viewport: Viewport) bool {
    if (name.len > max_feature_name_len) {
        return false;
    }
    var buf: [max_feature_name_len]u8 = undefined;
    const lname = stripDevice(std.ascii.lowerString(&buf, name));

    if (std.mem.eql(u8, lname, "width")) return viewport.width > 0;
    if (std.mem.eql(u8, lname, "height")) return viewport.height > 0;
    if (std.mem.eql(u8, lname, "orientation")) return true;
    if (std.mem.eql(u8, lname, "hover") or std.mem.eql(u8, lname, "any-hover")) return true;
    if (std.mem.eql(u8, lname, "pointer") or std.mem.eql(u8, lname, "any-pointer")) return true;
    if (std.mem.eql(u8, lname, "color")) return true;
    if (std.mem.eql(u8, lname, "update")) return true;
    if (std.mem.eql(u8, lname, "color-gamut")) return true;
    if (std.mem.eql(u8, lname, "display-mode")) return true;
    if (std.mem.eql(u8, lname, "scripting")) return true;
    if (std.mem.eql(u8, lname, "resolution")) return true;
    return false;
}

/// Parse `<int>px`, `<int>em` (1em=16px), `<int>rem`, or bare `0`.
/// Negative lengths are rejected per the Media Queries spec (`<length>` in
/// media features may not be negative). Returns null on any other form.
fn parseResolutionDppx(value: []const u8) ?f64 {
    const trimmed = std.mem.trim(u8, value, &std.ascii.whitespace);
    if (trimmed.len == 0 or trimmed[0] == '-') return null;
    var i: usize = 0;
    if (i < trimmed.len and trimmed[i] == '+') i += 1;
    const num_start = i;
    while (i < trimmed.len and (std.ascii.isDigit(trimmed[i]) or trimmed[i] == '.')) i += 1;
    if (i == num_start) return null;
    const num = std.fmt.parseFloat(f64, trimmed[num_start..i]) catch return null;
    if (num < 0) return null;
    const unit = std.mem.trim(u8, trimmed[i..], &std.ascii.whitespace);
    if (std.ascii.eqlIgnoreCase(unit, "dppx") or std.ascii.eqlIgnoreCase(unit, "x")) return num;
    if (std.ascii.eqlIgnoreCase(unit, "dpi")) return num / 96.0;
    if (std.ascii.eqlIgnoreCase(unit, "dpcm")) return (num * 2.54) / 96.0;
    return null;
}

const testing = std.testing;

test "MediaQuery: empty query is false" {
    try testing.expect(!matches("", Viewport.default));
    try testing.expect(!matches("   ", Viewport.default));
}

test "MediaQuery: bare media types" {
    const v = Viewport.default;
    try testing.expect(matches("all", v));
    try testing.expect(matches("screen", v));
    try testing.expect(matches("ALL", v));
    try testing.expect(matches("Screen", v));
    try testing.expect(!matches("print", v));
    try testing.expect(!matches("speech", v));
    try testing.expect(!matches("tv", v));
}

test "MediaQuery: unknown ident is false" {
    try testing.expect(!matches("foo", Viewport.default));
    try testing.expect(!matches("braille", Viewport.default));
}

test "MediaQuery: min-width on 1920x1080 viewport" {
    const v = Viewport.default;
    try testing.expect(matches("(min-width: 1px)", v));
    try testing.expect(matches("(min-width: 600px)", v));
    try testing.expect(matches("(min-width: 1920px)", v));
    try testing.expect(!matches("(min-width: 1921px)", v));
    try testing.expect(!matches("(min-width: 3000px)", v));
}

test "MediaQuery: max-width" {
    const v = Viewport.default;
    try testing.expect(matches("(max-width: 1920px)", v));
    try testing.expect(matches("(max-width: 2000px)", v));
    try testing.expect(!matches("(max-width: 1919px)", v));
    try testing.expect(!matches("(max-width: 0)", v));
}

test "MediaQuery: width (exact)" {
    const v = Viewport.default;
    try testing.expect(matches("(width: 1920px)", v));
    try testing.expect(!matches("(width: 1921px)", v));
    try testing.expect(!matches("(width: 1919px)", v));
}

test "MediaQuery: min-height / max-height / height" {
    const v = Viewport.default;
    try testing.expect(matches("(min-height: 953px)", v));
    try testing.expect(!matches("(min-height: 954px)", v));
    try testing.expect(matches("(max-height: 953px)", v));
    try testing.expect(!matches("(max-height: 952px)", v));
    try testing.expect(matches("(height: 953px)", v));
    try testing.expect(!matches("(height: 954px)", v));
}

test "MediaQuery: device-width / device-height" {
    const v = Viewport.default;
    try testing.expect(matches("(min-device-width: 1px)", v));
    try testing.expect(matches("(min-device-width: 1920px)", v));
    try testing.expect(!matches("(min-device-width: 1921px)", v));
    try testing.expect(matches("(max-device-width: 1920px)", v));
    try testing.expect(!matches("(max-device-width: 1919px)", v));
    try testing.expect(matches("(device-width: 1920px)", v));
    try testing.expect(!matches("(device-width: 1919px)", v));

    try testing.expect(matches("(min-device-height: 1080px)", v));
    try testing.expect(!matches("(min-device-height: 1081px)", v));
    try testing.expect(matches("(max-device-height: 1080px)", v));
    try testing.expect(!matches("(max-device-height: 1079px)", v));
    try testing.expect(matches("(device-height: 1080px)", v));
    try testing.expect(!matches("(device-height: 1081px)", v));

    // boolean form and case-insensitivity
    try testing.expect(matches("(device-width)", v));
    try testing.expect(matches("(device-height)", v));
    try testing.expect(matches("(MIN-DEVICE-WIDTH: 1px)", v));

    // same unit and malformed-value handling as the non-device features
    try testing.expect(matches("(min-device-width: 120em)", v)); // 1920px
    try testing.expect(!matches("(min-device-width: 121em)", v));
    try testing.expect(matches("(min-device-width: -1999px)", v));
    try testing.expect(!matches("(min-device-width: foo)", v));
    try testing.expect(matches("(min-device-width: 0)", v));

    // Resizing the viewport does not resize the device; orientation follows the viewport.
    const small = Viewport{ .width = 375, .height = 667 };
    try testing.expect(matches("(min-device-width: 1024px)", small));
    try testing.expect(matches("(max-width: 480px) and (orientation: portrait)", small));
    try testing.expect(!matches("(max-device-width: 480px) and (orientation: portrait)", small));
}

test "MediaQuery: orientation" {
    const v = Viewport.default;
    try testing.expect(matches("(orientation: landscape)", v));
    try testing.expect(!matches("(orientation: portrait)", v));

    const portrait: Viewport = .{ .width = 600, .height = 800 };
    try testing.expect(!matches("(orientation: landscape)", portrait));
    try testing.expect(matches("(orientation: portrait)", portrait));

    const square: Viewport = .{ .width = 500, .height = 500 };
    try testing.expect(!matches("(orientation: landscape)", square));
    try testing.expect(matches("(orientation: portrait)", square));
}

test "MediaQuery: combined with `and`" {
    const v = Viewport.default;
    try testing.expect(matches("screen and (min-width: 600px)", v));
    try testing.expect(!matches("print and (min-width: 600px)", v));
    try testing.expect(matches("(min-width: 600px) and (max-width: 2000px)", v));
    try testing.expect(!matches("(min-width: 600px) and (max-width: 1000px)", v));
    try testing.expect(matches("all and (orientation: landscape)", v));
}

test "MediaQuery: `not` negates" {
    const v = Viewport.default;
    try testing.expect(matches("not print", v));
    try testing.expect(!matches("not screen", v));
    try testing.expect(!matches("not (min-width: 600px)", v));
    try testing.expect(matches("not (min-width: 3000px)", v));
}

test "MediaQuery: comma is OR" {
    const v = Viewport.default;
    try testing.expect(matches("print, screen", v));
    try testing.expect(matches("(max-width: 100px), (min-width: 600px)", v));
    try testing.expect(!matches("(max-width: 100px), (min-width: 3000px)", v));
    try testing.expect(matches("foo, screen", v));
}

test "MediaQuery: `only` is no-op" {
    const v = Viewport.default;
    try testing.expect(matches("only screen", v));
    try testing.expect(matches("only screen and (min-width: 600px)", v));
    try testing.expect(!matches("only print", v));
}

test "MediaQuery: em units (1em=16px)" {
    const v = Viewport.default;
    try testing.expect(matches("(min-width: 30em)", v)); // 480px <= 1920px
    try testing.expect(matches("(min-width: 120em)", v)); // 1920px == 1920
    try testing.expect(!matches("(min-width: 121em)", v)); // 1936px > 1920
}

test "MediaQuery: rem treated as em" {
    const v = Viewport.default;
    try testing.expect(matches("(min-width: 30rem)", v));
    try testing.expect(!matches("(min-width: 121rem)", v));
}

test "MediaQuery: bare 0 is valid" {
    const v = Viewport.default;
    try testing.expect(matches("(min-width: 0)", v));
    try testing.expect(!matches("(max-width: 0)", v));
}

test "MediaQuery: unknown feature is false" {
    const v = Viewport.default;
    try testing.expect(!matches("(monochrome)", v));
    try testing.expect(!matches("(prefers-color-scheme: dark)", v));
    try testing.expect(!matches("(prefers-reduced-motion: reduce)", v));
    try testing.expect(matches("(hover: hover)", v));
    try testing.expect(matches("(pointer: fine)", v));
    try testing.expect(!matches("(pointer: coarse)", v));
    try testing.expect(!matches("(any-pointer: coarse)", v));
    try testing.expect(!matches("(any-hover: none)", v));
    try testing.expect(matches("(color)", v));
}

test "MediaQuery: touch desktop keeps a fine primary pointer" {
    const touch = InputDevices{ .mobile = false, .touch = true };
    try testing.expect(matchesPointer("pointer", "fine", touch));
    try testing.expect(!matchesPointer("pointer", "coarse", touch));
    try testing.expect(matchesPointer("any-pointer", "fine", touch));
    try testing.expect(matchesPointer("any-pointer", "coarse", touch));
    try testing.expect(!matchesPointer("any-pointer", "none", touch));
    try testing.expect(matchesHover("hover", "hover", touch));
    try testing.expect(!matchesHover("hover", "none", touch));
    try testing.expect(matchesHover("any-hover", "hover", touch));
    try testing.expect(matchesHover("any-hover", "none", touch));
    try testing.expect(!matchesHover("any-hover", "on-demand", touch));

    const phone = InputDevices{ .mobile = true, .touch = true };
    try testing.expect(!matchesPointer("pointer", "fine", phone));
    try testing.expect(matchesPointer("pointer", "coarse", phone));
    try testing.expect(!matchesPointer("any-pointer", "fine", phone));
    try testing.expect(matchesPointer("any-pointer", "coarse", phone));
    try testing.expect(matchesHover("hover", "none", phone));
    try testing.expect(!matchesHover("any-hover", "hover", phone));
    try testing.expect(matchesHover("any-hover", "none", phone));
}

test "MediaQuery: malformed value is false" {
    const v = Viewport.default;
    try testing.expect(!matches("(min-width: foo)", v));
    try testing.expect(!matches("(min-width:)", v));
    try testing.expect(matches("(min-width: -100px)", v));
    try testing.expect(!matches("(min-width: 100xx)", v));
}

test "MediaQuery: boolean form (feature presence)" {
    const v = Viewport.default;
    try testing.expect(matches("(width)", v));
    try testing.expect(matches("(height)", v));
    try testing.expect(matches("(orientation)", v));
    try testing.expect(!matches("(monochrome)", v));
    try testing.expect(matches("(color)", v));
}

test "MediaQuery: viewport-default values" {
    const v = Viewport.default;
    try testing.expectEqual(@as(u32, 1920), v.width);
    try testing.expectEqual(@as(u32, 953), v.height);
}

test "MediaQuery: leading whitespace and case" {
    const v = Viewport.default;
    try testing.expect(matches("  (MIN-WIDTH: 600PX)  ", v));
    try testing.expect(matches("SCREEN AND (Min-Width: 600px)", v));
}

test "MediaQuery: malformed query is false" {
    const v = Viewport.default;
    try testing.expect(!matches("(", v));
    try testing.expect(!matches("(min-width: 600px", v));
    try testing.expect(!matches("@@@", v));
}

test "MediaQuery: not print is true on screen viewport" {
    // Common pattern: `<style media="not print">`
    const v = Viewport.default;
    try testing.expect(matches("not print", v));
}

test "MediaQuery: common responsive breakpoint" {
    // Pattern: hide one of mobile/desktop CTA duplicates above a breakpoint.
    const v = Viewport.default; // 1920×953 content box — desktop side.
    try testing.expect(matches("(min-width: 768px)", v));
    try testing.expect(!matches("(max-width: 767px)", v));
}

test "MediaQuery: comments are stripped" {
    const v = Viewport.default;
    // Comment between tokens.
    try testing.expect(matches("screen and /*hidden*/ (min-width: 1px)", v));
    // Comment at the start.
    try testing.expect(matches("/* leading */ screen", v));
    // Comment that would otherwise change parens depth.
    try testing.expect(matches("(min-width: /* hi */ 600px)", v));
    // Comment containing a comma — must not split the query.
    try testing.expect(matches("screen /*, print*/", v));
    // Unclosed comment falls through to the parser, which fails closed.
    try testing.expect(!matches("/* unterminated", v));
}

test "MediaQuery: em / rem overflow fails closed" {
    const v = Viewport.default;
    // 268435456 × 16 overflows u32 (would wrap to 0); the evaluator must
    // treat the length as unparseable and the query as non-matching.
    try testing.expect(!matches("(min-width: 268435456em)", v));
    try testing.expect(!matches("(min-width: 268435456rem)", v));
    // Just below the overflow threshold still parses (but doesn't match
    // because 268435455 × 16 > viewport width).
    try testing.expect(!matches("(min-width: 268435455em)", v));
}

test "MediaQuery: absolute units, fractional values, MQ4 ranges and ratios" {
    const v = Viewport{ .width = 960, .height = 540, .scale = 2 };
    try testing.expect(matches("(min-width: 5cm) and (min-height: 50mm) and (min-width: 10pt)", v));
    try testing.expect(matches("(min-width: 1in) and (width: 100vw)", v));
    try testing.expect(matches("(width >= 600.5px)", v));
    try testing.expect(matches("(600px <= width < 1200px)", v));
    try testing.expect(matches("(1200px > width >= 60em)", v));
    try testing.expect(matches("(aspect-ratio: 16/9) and (min-resolution: 192dpi)", v));
    try testing.expect(matches("(width: 960.0px) and (height > 0.5em)", v));
    try testing.expect(!matches("(width <= 600px)", v));
    try testing.expect(!matches("(width < 100px)", v));
    try testing.expect(!matches("(600px <= width >= 1200px)", v));
    try testing.expect(!matches("(1/0 < aspect-ratio)", v));
    try testing.expect(!matches("(resolution > 2dppx)", v));
    try testing.expect(!matches("(width < 20wat)", v));
}

test "MediaQuery: whitespace-tight and -loose features" {
    const v = Viewport.default;
    try testing.expect(matches("(min-width:600px)", v));
    try testing.expect(matches("( min-width : 600px )", v));
    try testing.expect(matches("(  min-width  :  600px  )", v));
}

test "MediaQuery: additional comment placements" {
    const v = Viewport.default;
    // Two adjacent comments between tokens.
    try testing.expect(matches("screen /*a*/ /*b*/ and (min-width: 1px)", v));
    // Comments on both sides of the feature content.
    try testing.expect(matches("(/*a*/ min-width: 600px /*b*/)", v));
    // Comment that contains a colon — must not be confused with the
    // feature's `:` separator.
    try testing.expect(matches("(/* foo:bar */ min-width: 600px)", v));
    // Comment that contains parens — must not derail paren matching.
    try testing.expect(matches("(min-width: 600px /* ) ( */ )", v));
}

test "MediaQuery: u32 boundaries on length" {
    const v = Viewport.default;
    // u32 max parses; the viewport (1920) doesn't reach it.
    try testing.expect(!matches("(min-width: 4294967295px)", v));
    // Beyond u32 max overflows parseInt and fails closed.
    try testing.expect(!matches("(min-width: 4294967296px)", v));
    try testing.expect(!matches("(min-width: 9999999999px)", v));
}

test "MediaQuery: chrome desktop environment features" {
    const v = Viewport.default;
    try testing.expect(matches("(color-gamut: srgb)", v));
    try testing.expect(!matches("(color-gamut: rec2020)", v));
    try testing.expect(matches("(display-mode: browser)", v));
    try testing.expect(!matches("(display-mode: fullscreen)", v));
    try testing.expect(matches("(prefers-contrast: no-preference)", v));
    try testing.expect(matches("(forced-colors: none)", v));
    try testing.expect(matches("(scripting: enabled)", v));
    try testing.expect(matches("(resolution: 96dpi)", v));
    try testing.expect(matches("(resolution: 1dppx)", v));
    try testing.expect(matches("(device-pixel-ratio: 1)", v));
    try testing.expect(!matches("(device-pixel-ratio: 2)", v));
}

test "MediaQuery: empty parens" {
    const v = Viewport.default;
    try testing.expect(!matches("()", v));
    try testing.expect(!matches("(   )", v));
    try testing.expect(!matches("screen and ()", v));
}

test "MediaQuery: long AND chains" {
    const v = Viewport.default;
    try testing.expect(matches(
        "screen and (min-width: 600px) and (max-width: 2000px) and (orientation: landscape)",
        v,
    ));
    try testing.expect(!matches(
        "screen and (min-width: 600px) and (max-width: 1000px) and (orientation: landscape)",
        v,
    ));
}

test "MediaQuery: not all is always false" {
    try testing.expect(!matches("not all", Viewport.default));
}

test "MediaQuery: not applies to the whole query" {
    const v = Viewport.default;
    // For 1920×1080: (min-width:3000px)=false, (orientation:landscape)=true.
    // Combined feature match is false; `not` flips it to true.
    try testing.expect(matches("not (min-width: 3000px) and (orientation: landscape)", v));
    // Both branches true → combined true → `not` flips to false.
    try testing.expect(!matches("not (min-width: 1px) and (orientation: landscape)", v));
}

test "MediaQuery: multibyte UTF-8 tokens fail closed" {
    const v = Viewport.default;
    // Unsupported feature name with a multi-byte character.
    try testing.expect(!matches("(café-width: 600px)", v));
    // Multi-byte identifier in media-type position.
    try testing.expect(!matches("café", v));
}

test "MediaQuery: trailing unterminated comment fails closed" {
    const v = Viewport.default;
    // A valid prefix followed by an unbalanced `/* ...` must still evaluate
    // to false. Without an explicit guard, the inline comment-skipper would
    // silently consume the rest of the input and return whatever the prefix
    // already parsed to.
    try testing.expect(!matches("screen /* unterminated", v));
    try testing.expect(!matches("(min-width: 600px) /* unterminated", v));
    // Terminated then unterminated.
    try testing.expect(!matches("screen /* a */ /* b", v));
}
