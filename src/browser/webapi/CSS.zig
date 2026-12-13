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
const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const units = @import("../css/units.zig");
const Tokenizer = @import("../css/Tokenizer.zig");

const CSS = @This();
_pad: bool = false,

pub const init: CSS = .{};

pub fn parseDimension(value: []const u8) ?f64 {
    if (parseCalcProduct(value)) |v| return v;
    const parsed = units.parse(value) catch return null;
    return switch (parsed.unit) {
        .none, .px => parsed.value,
        else => null,
    };
}

/// `calc(260px * 1)` / `calc(1.25 * 50px)`. GeeTest 4 injects this after it
/// substitutes the font scale. A `var()` operand stays unresolved so a missing
/// custom property does not become an explicit size.
fn parseCalcProduct(value: []const u8) ?f64 {
    const trimmed = std.mem.trim(u8, value, " \t");
    if (trimmed.len < 6 or trimmed[trimmed.len - 1] != ')') return null;
    if (!std.ascii.startsWithIgnoreCase(trimmed, "calc(")) return null;
    const inner = std.mem.trim(u8, trimmed["calc(".len .. trimmed.len - 1], " \t");
    if (std.mem.indexOfScalar(u8, inner, '(') != null) return null;
    const star = std.mem.indexOfScalar(u8, inner, '*') orelse return null;
    if (std.mem.indexOfScalar(u8, inner[star + 1 ..], '*') != null) return null;

    const left = parseCalcFactor(inner[0..star]) orelse return null;
    const right = parseCalcFactor(inner[star + 1 ..]) orelse return null;
    if (left.px == right.px) return null;
    return left.value * right.value;
}

const CalcFactor = struct { value: f64, px: bool };

fn parseCalcFactor(token: []const u8) ?CalcFactor {
    const t = std.mem.trim(u8, token, " \t");
    if (t.len == 0) return null;
    if (std.ascii.endsWithIgnoreCase(t, "px")) {
        const n = std.fmt.parseFloat(f64, std.mem.trim(u8, t[0 .. t.len - 2], " \t")) catch return null;
        return .{ .value = n, .px = true };
    }
    for (t) |c| {
        if (!std.ascii.isDigit(c) and c != '.' and c != '-' and c != '+') return null;
    }
    const n = std.fmt.parseFloat(f64, t) catch return null;
    return .{ .value = n, .px = false };
}

// parseDimension plus viewport-relative units, which the faux layout
// resolves against the page viewport.
pub fn parseDimensionViewport(value: []const u8, frame: *Frame) ?f64 {
    if (parseCalcProduct(value)) |v| return v;
    const parsed = units.parse(value) catch return null;
    return switch (parsed.unit) {
        .none, .px => parsed.value,
        .vh => parsed.value * @as(f64, @floatFromInt(frame.frameViewport().height)) / 100.0,
        .vw => parsed.value * @as(f64, @floatFromInt(frame.frameViewport().width)) / 100.0,
        else => null,
    };
}

// Extract the X value from a transfrom. This could come from a translate,
// translatex, translate3d or matrix function.
pub fn parseTranslateX(value: []const u8) f64 {
    var total: f64 = 0.0;
    var tokenizer: Tokenizer = .{ .input = value };
    while (tokenizer.next()) |token| {
        const name = switch (token) {
            .function => |name| name,
            else => continue,
        };
        const x_arg: usize = blk: {
            if (std.ascii.eqlIgnoreCase(name, "translatex") or std.ascii.eqlIgnoreCase(name, "translate") or std.ascii.eqlIgnoreCase(name, "translate3d")) {
                // x is the first arg in all these cases
                break :blk 0;
            }
            if (std.ascii.eqlIgnoreCase(name, "matrix")) {
                // x is the 4th arg in the matrix
                break :blk 4;
            }
            continue;
        };

        var arg: usize = 0;
        while (tokenizer.next()) |t| {
            switch (t) {
                .close_parenthesis => break,
                .comma => arg += 1,
                .number => |n| if (arg == x_arg) {
                    total += n.value;
                },
                .dimension => |d| if (arg == x_arg and std.ascii.eqlIgnoreCase(d.unit, "px")) {
                    total += d.value;
                },
                else => {},
            }
        }
    }
    return total;
}

/// Escapes a CSS identifier string
/// https://drafts.csswg.org/cssom/#the-css.escape()-method
pub fn escape(value: []const u8, frame: *Frame) ![]const u8 {
    if (value.len == 0) {
        return "";
    }

    const first = value[0];
    if (first == '-' and value.len == 1) {
        return "\\-";
    }

    // Count how many characters we need for the output
    var out_len: usize = escapeLen(true, first);
    for (value[1..], 0..) |c, i| {
        // Second char (i==0) is a digit and first is '-', needs hex escape
        if (i == 0 and first == '-' and c >= '0' and c <= '9') {
            out_len += 2 + hexDigitsNeeded(c);
        } else {
            out_len += escapeLen(false, c);
        }
    }

    if (out_len == value.len) {
        return value;
    }

    const result = try frame.local_arena.alloc(u8, out_len);
    var pos: usize = 0;

    if (needsEscape(true, first)) {
        pos = writeEscape(true, result, first);
    } else {
        result[0] = first;
        pos = 1;
    }

    for (value[1..], 0..) |c, i| {
        // Second char (i==0) is a digit and first is '-', needs hex escape
        if (i == 0 and first == '-' and c >= '0' and c <= '9') {
            result[pos] = '\\';
            const hex_str = std.fmt.bufPrint(result[pos + 1 ..], "{x} ", .{c}) catch unreachable;
            pos += 1 + hex_str.len;
        } else if (!needsEscape(false, c)) {
            result[pos] = c;
            pos += 1;
        } else {
            pos += writeEscape(false, result[pos..], c);
        }
    }

    return result;
}

pub fn supports(property_or_condition: []const u8, value: ?[]const u8) bool {
    _ = property_or_condition;
    _ = value;
    return true;
}

fn escapeLen(comptime is_first: bool, c: u8) usize {
    if (needsEscape(is_first, c) == false) {
        return 1;
    }
    if (c == 0) {
        return "\u{FFFD}".len;
    }
    if (isHexEscape(c) or ((comptime is_first) and c >= '0' and c <= '9')) {
        // Will be escaped as \XX (backslash + 1-6 hex digits + space)
        return 2 + hexDigitsNeeded(c);
    }
    // Escaped as \C (backslash + character)
    return 2;
}

fn needsEscape(comptime is_first: bool, c: u8) bool {
    if (comptime is_first) {
        if (c >= '0' and c <= '9') {
            return true;
        }
    }

    // Characters that need escaping
    return switch (c) {
        0...0x1F, 0x7F => true,
        '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '.', '/', ':', ';', '<', '=', '>', '?', '@', '[', '\\', ']', '^', '`', '{', '|', '}', '~' => true,
        ' ' => true,
        else => false,
    };
}

fn isHexEscape(c: u8) bool {
    return (c >= 0x00 and c <= 0x1F) or c == 0x7F;
}

fn hexDigitsNeeded(c: u8) usize {
    if (c < 0x10) {
        return 1;
    }
    return 2;
}

fn writeEscape(comptime is_first: bool, buf: []u8, c: u8) usize {
    if (c == 0) {
        // NULL character becomes replacement character (no backslash)
        const replacement = "\u{FFFD}";
        @memcpy(buf[0..replacement.len], replacement);
        return replacement.len;
    }

    buf[0] = '\\';
    var data = buf[1..];

    if (isHexEscape(c) or ((comptime is_first) and c >= '0' and c <= '9')) {
        const hex_str = std.fmt.bufPrint(data, "{x} ", .{c}) catch unreachable;
        return 1 + hex_str.len;
    }

    data[0] = c;
    return 2;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(CSS);

    pub const Meta = struct {
        pub const name = "Css";

        // Per the CSSOM spec, CSS is a namespace object — members are own
        // properties so Object.entries(CSS) returns them.
        pub const own_properties = true;

        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
        pub const empty_with_no_proto = true;
    };

    pub const escape = bridge.function(CSS.escape, .{ .static = true });
    pub const supports = bridge.function(CSS.supports, .{ .static = true });
};

const testing = @import("../../testing.zig");
test "WebApi: CSS" {
    try testing.htmlRunner("css.html", .{});
}

test "parseDimension: GeeTest calc product" {
    try std.testing.expectApproxEqAbs(@as(f64, 260), CSS.parseDimension("calc(260px * 1)").?, 0.001);
    try std.testing.expectApproxEqAbs(@as(f64, 325), CSS.parseDimension("calc(260px * 1.25)").?, 0.001);
    try std.testing.expectApproxEqAbs(@as(f64, 50), CSS.parseDimension("calc(1 * 50px)").?, 0.001);
    try std.testing.expect(CSS.parseDimension("calc(260px * var(--base-font-size))") == null);
}
