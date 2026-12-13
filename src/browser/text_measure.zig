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

// Deterministic DOM fallback only. This intentionally does not claim to shape
// scripts, apply kerning, or select fonts; a real shaping backend can replace
// this module without changing SVGTextContentElement.

// Character counts and indices are UTF-16 code units, to match DOM string
// semantics: an astral codepoint is two addressable characters in browsers.
pub fn utf16Length(text: []const u8) u32 {
    var iterator = std.unicode.Utf8Iterator{ .bytes = text, .i = 0 };
    var result: u32 = 0;
    while (iterator.nextCodepoint()) |codepoint| {
        result += unitLength(codepoint);
    }
    return result;
}

fn unitLength(codepoint: u21) u32 {
    return if (codepoint >= 0x10000) 2 else 1;
}

pub fn width(text: []const u8, font_size: f64) f64 {
    return widthForFamily(text, font_size, "");
}

/// Chrome-win: a name this machine does not resolve uses the default
/// sans-serif advance. Installed named fonts get a stable scale so GeeTest
/// font enumeration sees a real desktop set, not "every face is identical".
pub fn widthForFamily(text: []const u8, font_size: f64, family: []const u8) f64 {
    if (probeBox(text, font_size, family)) |box| return box.width;
    // The 14px qimei scale inverts monospace against sans-serif. Turnstile's
    // font probe is a 72px span, so that size uses this Chrome's widths.
    if (chrome72Width(text, font_size, family)) |w| return w;
    var iterator = std.unicode.Utf8Iterator{ .bytes = text, .i = 0 };
    var result: f64 = 0;
    while (iterator.nextCodepoint()) |codepoint| result += advance(codepoint, font_size);
    return result * familyScale(family) * fingerprintScale();
}

/// No profile keeps the generic advance the canvas tests lock. A loaded
/// profile scales with its canvas seed, so two registrations are not one width.
/// Seed 0 on this machine is the captured Arial width of "qimei" at 14px.
fn fingerprintScale() f64 {
    const snap = @import("fingerprint.zig").get() orelse return 1;
    if (snap.raw.canvas_seed == 0) {
        if (@import("measured_chrome.zig").isThisMachine()) return 33.455 / 42.0;
        return 1;
    }
    const slot = snap.raw.canvas_seed % 800;
    var scale = 0.76 + @as(f64, @floatFromInt(slot)) * 0.0001;
    const captured = 33.455 / 42.0;
    if (@abs(scale - captured) < 0.00005) scale += 0.002;
    return scale;
}

pub fn firstFamily(font: []const u8) []const u8 {
    var rest = stackBody(font);
    if (std.mem.indexOfScalar(u8, rest, ',')) |c| rest = rest[0..c];
    return std.mem.trim(u8, rest, " \t'\"");
}

pub fn isInstalledFamily(family: []const u8) bool {
    if (family.len == 0) return false;
    if (isGenericFamily(family)) return true;
    return installedFamily(family) != null;
}

fn isGenericFamily(family: []const u8) bool {
    const generics = [_][]const u8{
        "sans-serif",   "serif",      "monospace",     "cursive",
        "fantasy",      "system-ui",  "ui-sans-serif", "ui-serif",
        "ui-monospace", "ui-rounded",
    };
    for (generics) |g| {
        if (eqlIgnoreCase(family, g)) return true;
    }
    return false;
}

fn familyScale(family: []const u8) f64 {
    var rest = stackBody(family);
    if (rest.len == 0) return genericScale("sans-serif");
    while (rest.len > 0) {
        const comma = std.mem.indexOfScalar(u8, rest, ',') orelse rest.len;
        const name = std.mem.trim(u8, rest[0..comma], " \t'\"");
        rest = if (comma == rest.len) rest[rest.len..] else skipSpace(rest[comma + 1 ..]);
        if (name.len == 0) continue;
        if (isGenericFamily(name)) return genericScale(name);
        if (installedFamily(name)) |row| return row.scale;
    }
    // The stack named only faces that are not installed. Chrome then uses its
    // last-resort face, which is not Arial, so a canary like "mmllii" must
    // not measure the same as Arial or the canary looks installed and Arial
    // looks missing.
    return genericScale("serif");
}

/// Size prefix ("72px Arial", `11pt "Times New Roman"`) is skipped. The rest is the stack.
fn skipSpace(s: []const u8) []const u8 {
    var i: usize = 0;
    while (i < s.len and (s[i] == ' ' or s[i] == '\t')) i += 1;
    return s[i..];
}

fn stackBody(family: []const u8) []const u8 {
    if (lastSizeEnd(family)) |end| return skipSpace(family[end..]);
    return family;
}

/// Index just after the last CSS font-size token. `px` alone misses `11pt`.
fn lastSizeEnd(font: []const u8) ?usize {
    const units = [_][]const u8{ "px", "pt", "pc", "rem", "em", "ex", "ch", "%" };
    var i: usize = 0;
    var found: ?usize = null;
    while (i < font.len) {
        const boundary = i == 0 or font[i - 1] == ' ' or font[i - 1] == '\t';
        if (boundary) {
            if (sizeTokenLen(font[i..], &units)) |n| {
                found = i + n;
                i += n;
                continue;
            }
        }
        i += 1;
    }
    return found;
}

fn sizeTokenLen(s: []const u8, units: []const []const u8) ?usize {
    var i: usize = 0;
    var saw_digit = false;
    while (i < s.len and (std.ascii.isDigit(s[i]) or s[i] == '.')) : (i += 1) {
        if (std.ascii.isDigit(s[i])) saw_digit = true;
    }
    if (!saw_digit) return null;
    var ulen: usize = 0;
    for (units) |u| {
        if (i + u.len <= s.len and std.ascii.eqlIgnoreCase(s[i..][0..u.len], u) and u.len > ulen) ulen = u.len;
    }
    if (ulen == 0) return null;
    i += ulen;
    if (i < s.len and s[i] == '/') {
        var j = i + 1;
        var saw = false;
        while (j < s.len and (std.ascii.isDigit(s[j]) or s[j] == '.')) : (j += 1) {
            if (std.ascii.isDigit(s[j])) saw = true;
        }
        if (saw) {
            i = j;
            var extra: usize = 0;
            for (units) |u| {
                if (i + u.len <= s.len and std.ascii.eqlIgnoreCase(s[i..][0..u.len], u) and u.len > extra) extra = u.len;
            }
            i += extra;
        }
    }
    return i;
}

/// Windows generics are not one width. sans-serif tracks Arial; serif and
/// monospace must differ, or "Arial, monospace" compares equal to the
/// monospace baseline and the face looks missing.
fn genericScale(name: []const u8) f64 {
    if (eqlIgnoreCase(name, "monospace") or eqlIgnoreCase(name, "ui-monospace")) return 1.2;
    if (eqlIgnoreCase(name, "serif") or eqlIgnoreCase(name, "ui-serif")) return 0.92;
    if (eqlIgnoreCase(name, "cursive")) return 1.07;
    if (eqlIgnoreCase(name, "fantasy")) return 1.16;
    if (eqlIgnoreCase(name, "system-ui") or eqlIgnoreCase(name, "ui-sans-serif") or eqlIgnoreCase(name, "ui-rounded")) return 1.01;
    return 1.0;
}

const FontRow = struct {
    name: []const u8,
    scale: f64,
};

fn installedFamily(family: []const u8) ?FontRow {
    const rows = installed_fonts;
    var lo: usize = 0;
    var hi: usize = rows.len;
    while (lo < hi) {
        const mid = (lo + hi) / 2;
        const cmp = orderIgnoreCase(family, rows[mid].name);
        if (cmp == .lt) {
            hi = mid;
        } else if (cmp == .gt) {
            lo = mid + 1;
        } else {
            return rows[mid];
        }
    }
    return null;
}

fn eqlIgnoreCase(a: []const u8, b: []const u8) bool {
    return orderIgnoreCase(a, b) == .eq;
}

fn orderIgnoreCase(a: []const u8, b: []const u8) std.math.Order {
    const n = @min(a.len, b.len);
    for (0..n) |i| {
        const ca = std.ascii.toLower(a[i]);
        const cb = std.ascii.toLower(b[i]);
        if (ca < cb) return .lt;
        if (ca > cb) return .gt;
    }
    if (a.len < b.len) return .lt;
    if (a.len > b.len) return .gt;
    return .eq;
}

// Sorted ASCII names. Scale is relative to the generic sans-serif advance.
const installed_fonts = [_]FontRow{
    .{ .name = "arial", .scale = 1.0 },
    .{ .name = "arial black", .scale = 1.14 },
    .{ .name = "calibri", .scale = 0.96 },
    .{ .name = "cambria", .scale = 0.94 },
    .{ .name = "candara", .scale = 0.97 },
    .{ .name = "comic sans ms", .scale = 1.07 },
    .{ .name = "consolas", .scale = 1.05 },
    .{ .name = "courier new", .scale = 1.09 },
    .{ .name = "dengxian", .scale = 1.06 },
    .{ .name = "fangsong", .scale = 1.03 },
    .{ .name = "georgia", .scale = 0.95 },
    .{ .name = "impact", .scale = 0.88 },
    .{ .name = "kaiti", .scale = 0.98 },
    .{ .name = "lucida console", .scale = 1.06 },
    .{ .name = "lucida sans unicode", .scale = 1.02 },
    .{ .name = "microsoft jhenghei", .scale = 1.01 },
    .{ .name = "microsoft sans serif", .scale = 0.99 },
    .{ .name = "microsoft yahei", .scale = 1.02 },
    .{ .name = "ms gothic", .scale = 0.92 },
    .{ .name = "nsimsun", .scale = 1.08 },
    .{ .name = "palatino linotype", .scale = 0.93 },
    .{ .name = "segoe ui", .scale = 1.01 },
    .{ .name = "simhei", .scale = 0.97 },
    .{ .name = "simsun", .scale = 1.04 },
    .{ .name = "tahoma", .scale = 0.98 },
    .{ .name = "times new roman", .scale = 0.91 },
    .{ .name = "trebuchet ms", .scale = 0.97 },
    .{ .name = "verdana", .scale = 1.11 },
    .{ .name = "webdings", .scale = 1.16 },
    .{ .name = "wingdings", .scale = 1.18 },
};

pub fn substringWidth(text: []const u8, charnum: u32, nchars: u32, font_size: f64) !f64 {
    if (charnum >= utf16Length(text)) return error.IndexSizeError;
    const end = charnum +| nchars;

    // A glyph is measured whenever its unit range intersects the request, so
    // addressing either half of a surrogate pair yields the full glyph, like
    // Chrome does.
    var iterator = std.unicode.Utf8Iterator{ .bytes = text, .i = 0 };
    var unit: u32 = 0;
    var result: f64 = 0;
    while (iterator.nextCodepoint()) |codepoint| {
        const units = unitLength(codepoint);
        if (unit >= end) break;
        if (unit + units > charnum) result += advance(codepoint, font_size);
        unit += units;
    }
    return result;
}

fn advance(codepoint: u21, font_size: f64) f64 {
    if (isZeroWidth(codepoint)) return 0;
    if (codepoint == '\n' or codepoint == '\r') return 0;
    if (codepoint == '\t') return font_size * 1.32;
    if (std.ascii.isWhitespace(@intCast(@min(codepoint, 0x7f)))) return font_size * 0.33;
    if (isWide(codepoint)) return font_size;
    return font_size * 0.6;
}

fn isZeroWidth(codepoint: u21) bool {
    return codepoint == 0x200c or codepoint == 0x200d or
        (codepoint >= 0x0300 and codepoint <= 0x036f) or
        (codepoint >= 0x1ab0 and codepoint <= 0x1aff) or
        (codepoint >= 0x1dc0 and codepoint <= 0x1dff) or
        (codepoint >= 0x20d0 and codepoint <= 0x20ff) or
        (codepoint >= 0xfe00 and codepoint <= 0xfe0f) or
        (codepoint >= 0xfe20 and codepoint <= 0xfe2f) or
        (codepoint >= 0xe0100 and codepoint <= 0xe01ef);
}

fn isWide(codepoint: u21) bool {
    return (codepoint >= 0x1100 and codepoint <= 0x115f) or
        codepoint == 0x2329 or codepoint == 0x232a or
        (codepoint >= 0x2e80 and codepoint <= 0xa4cf) or
        (codepoint >= 0xac00 and codepoint <= 0xd7a3) or
        (codepoint >= 0xf900 and codepoint <= 0xfaff) or
        (codepoint >= 0xfe10 and codepoint <= 0xfe19) or
        (codepoint >= 0xfe30 and codepoint <= 0xfe6f) or
        (codepoint >= 0xff00 and codepoint <= 0xff60) or
        (codepoint >= 0xffe0 and codepoint <= 0xffe6) or
        (codepoint >= 0x1f000 and codepoint <= 0x1faff) or
        (codepoint >= 0x20000 and codepoint <= 0x3fffd);
}

const Glyph72 = struct {
    m: f64,
    i: f64,
    l: f64,
    w: f64,
    wide: f64,
    s13: f64,
    s14: f64,
    bang: f64,
    s16: f64,
    // "mmMwWLli10Oo#@" at 72px. Turnstile's font probe. Not the sum of the
    // single glyphs above: kerning makes that sum a different width.
    mix: f64,
};

// offsetWidth at 72px on this machine's Chrome. Columns are m, i, l, w, W,
// then the probe strings mmmmmmmmmmlli / mmmmmmmmmmmlli / mmmmmmmmmmlli! /
// mmmmmmmmmmmlliii. A lone space in a span collapses to 0; a space inside a
// string does not, so it is not stored here.
const chrome_72 = [_]struct { []const u8, Glyph72 }{
    .{ "arial", .{ .m = 60, .i = 16, .l = 16, .w = 52, .wide = 68, .s13 = 648, .s14 = 708, .bang = 668, .s16 = 740, .mix = 661 } },
    .{ "arial black", .{ .m = 72, .i = 24, .l = 24, .w = 68, .wide = 72, .s13 = 792, .s14 = 864, .bang = 816, .s16 = 912, .mix = 753 } },
    .{ "calibri", .{ .m = 58, .i = 17, .l = 17, .w = 51, .wide = 64, .s13 = 625, .s14 = 682, .bang = 648, .s16 = 715, .mix = 614 } },
    .{ "cambria", .{ .m = 60, .i = 20, .l = 20, .w = 56, .wide = 66, .s13 = 658, .s14 = 718, .bang = 679, .s16 = 758, .mix = 652 } },
    .{ "candara", .{ .m = 59, .i = 16, .l = 17, .w = 55, .wide = 64, .s13 = 638, .s14 = 697, .bang = 656, .s16 = 729, .mix = 630 } },
    .{ "comic sans ms", .{ .m = 56, .i = 20, .l = 20, .w = 49, .wide = 75, .s13 = 619, .s14 = 675, .bang = 636, .s16 = 715, .mix = 679 } },
    .{ "consolas", .{ .m = 40, .i = 40, .l = 40, .w = 40, .wide = 40, .s13 = 515, .s14 = 554, .bang = 554, .s16 = 633, .mix = 554 } },
    .{ "courier new", .{ .m = 43, .i = 43, .l = 43, .w = 43, .wide = 43, .s13 = 562, .s14 = 605, .bang = 605, .s16 = 691, .mix = 605 } },
    .{ "cursive", .{ .m = 36, .i = 36, .l = 36, .w = 36, .wide = 36, .s13 = 468, .s14 = 504, .bang = 504, .s16 = 576, .mix = 504 } },
    .{ "fangsong", .{ .m = 36, .i = 36, .l = 36, .w = 36, .wide = 36, .s13 = 468, .s14 = 504, .bang = 504, .s16 = 576, .mix = 504 } },
    .{ "fantasy", .{ .m = 56, .i = 20, .l = 20, .w = 48, .wide = 59, .s13 = 614, .s14 = 670, .bang = 634, .s16 = 709, .mix = 579 } },
    .{ "georgia", .{ .m = 63, .i = 21, .l = 21, .w = 53, .wide = 70, .s13 = 697, .s14 = 760, .bang = 720, .s16 = 802, .mix = 683 } },
    .{ "impact", .{ .m = 56, .i = 20, .l = 20, .w = 48, .wide = 59, .s13 = 614, .s14 = 670, .bang = 634, .s16 = 709, .mix = 579 } },
    .{ "kaiti", .{ .m = 36, .i = 36, .l = 36, .w = 36, .wide = 36, .s13 = 468, .s14 = 504, .bang = 504, .s16 = 576, .mix = 504 } },
    .{ "lucida console", .{ .m = 43, .i = 43, .l = 43, .w = 43, .wide = 43, .s13 = 564, .s14 = 607, .bang = 607, .s16 = 694, .mix = 607 } },
    .{ "microsoft jhenghei", .{ .m = 67, .i = 19, .l = 19, .w = 56, .wide = 72, .s13 = 723, .s14 = 790, .bang = 745, .s16 = 827, .mix = 712 } },
    .{ "microsoft yahei", .{ .m = 67, .i = 19, .l = 19, .w = 57, .wide = 73, .s13 = 732, .s14 = 800, .bang = 755, .s16 = 838, .mix = 720 } },
    .{ "monospace", .{ .m = 36, .i = 36, .l = 36, .w = 36, .wide = 36, .s13 = 468, .s14 = 504, .bang = 504, .s16 = 576, .mix = 504 } },
    .{ "palatino linotype", .{ .m = 64, .i = 21, .l = 21, .w = 60, .wide = 72, .s13 = 698, .s14 = 762, .bang = 719, .s16 = 804, .mix = 665 } },
    .{ "sans-serif", .{ .m = 67, .i = 20, .l = 20, .w = 58, .wide = 63, .s13 = 727, .s14 = 794, .bang = 751, .s16 = 834, .mix = 677 } },
    .{ "segoe ui", .{ .m = 62, .i = 17, .l = 17, .w = 52, .wide = 67, .s13 = 672, .s14 = 734, .bang = 693, .s16 = 769, .mix = 662 } },
    .{ "segoe ui emoji", .{ .m = 62, .i = 17, .l = 17, .w = 52, .wide = 67, .s13 = 672, .s14 = 734, .bang = 693, .s16 = 769, .mix = 662 } },
    .{ "serif", .{ .m = 70, .i = 24, .l = 24, .w = 60, .wide = 76, .s13 = 773, .s14 = 843, .bang = 795, .s16 = 891, .mix = 713 } },
    .{ "simsun", .{ .m = 36, .i = 36, .l = 36, .w = 36, .wide = 36, .s13 = 468, .s14 = 504, .bang = 504, .s16 = 576, .mix = 504 } },
    .{ "system-ui", .{ .m = 67, .i = 19, .l = 19, .w = 57, .wide = 73, .s13 = 732, .s14 = 800, .bang = 755, .s16 = 838, .mix = 720 } },
    .{ "tahoma", .{ .m = 60, .i = 16, .l = 16, .w = 53, .wide = 65, .s13 = 654, .s14 = 715, .bang = 678, .s16 = 748, .mix = 650 } },
    .{ "times new roman", .{ .m = 56, .i = 20, .l = 20, .w = 52, .wide = 68, .s13 = 620, .s14 = 676, .bang = 644, .s16 = 716, .mix = 642 } },
    .{ "trebuchet ms", .{ .m = 60, .i = 21, .l = 21, .w = 54, .wide = 61, .s13 = 661, .s14 = 720, .bang = 687, .s16 = 761, .mix = 620 } },
    .{ "verdana", .{ .m = 70, .i = 20, .l = 20, .w = 59, .wide = 71, .s13 = 760, .s14 = 830, .bang = 788, .s16 = 869, .mix = 733 } },
    .{ "webdings", .{ .m = 40, .i = 72, .l = 72, .w = 72, .wide = 39, .s13 = 618, .s14 = 658, .bang = 690, .s16 = 802, .mix = 911 } },
    .{ "wingdings", .{ .m = 69, .i = 56, .l = 54, .w = 42, .wide = 52, .s13 = 850, .s14 = 918, .bang = 924, .s16 = 1030, .mix = 942 } },
};

fn chrome72Width(text: []const u8, font_size: f64, family: []const u8) ?f64 {
    if (font_size < 71.5 or font_size > 72.5) return null;
    if (chrome72Skipped()) return null;
    var total = chrome72Text(chrome72Row(family), text);
    if (probeScale()) |scale| total *= scale;
    return total;
}

fn chrome72Skipped() bool {
    const snap = @import("fingerprint.zig").get() orelse return false;
    const platform = snap.str(.platform) orelse return false;
    if (std.mem.indexOf(u8, platform, "Linux") != null) return true;
    if (std.mem.indexOf(u8, platform, "Mac") != null) return true;
    return false;
}

fn chrome72Row(family: []const u8) Glyph72 {
    var rest = stackBody(family);
    while (rest.len > 0) {
        const comma = std.mem.indexOfScalar(u8, rest, ',') orelse rest.len;
        const name = std.mem.trim(u8, rest[0..comma], " \t'\"");
        rest = if (comma == rest.len) rest[rest.len..] else skipSpace(rest[comma + 1 ..]);
        if (name.len == 0) continue;
        if (chrome72Lookup(name)) |row| return row;
    }
    // This Chrome does not resolve ui-serif / ui-sans-serif / ui-monospace or an
    // unknown face. A bare name keeps the default sans-serif; a stack falls
    // through to the next face that does resolve.
    return chrome72Lookup("sans-serif") orelse chrome_72[0][1];
}

fn chrome72Lookup(name: []const u8) ?Glyph72 {
    var lo: usize = 0;
    var hi: usize = chrome_72.len;
    while (lo < hi) {
        const mid = (lo + hi) / 2;
        switch (orderIgnoreCase(name, chrome_72[mid][0])) {
            .eq => return chrome_72[mid][1],
            .lt => hi = mid,
            .gt => lo = mid + 1,
        }
    }
    return null;
}

fn chrome72Text(row: Glyph72, text: []const u8) f64 {
    if (std.mem.eql(u8, text, "mmMwWLli10Oo#@")) return row.mix;
    if (std.mem.eql(u8, text, "mmmmmmmmmmlli")) return row.s13;
    if (std.mem.eql(u8, text, "mmmmmmmmmmmlli")) return row.s14;
    if (std.mem.eql(u8, text, "mmmmmmmmmmlli!")) return row.bang;
    if (std.mem.eql(u8, text, "mmmmmmmmmmmlliii")) return row.s16;
    const avg = row.s13 / 13.0;
    var total: f64 = 0;
    var i: usize = 0;
    while (i < text.len) {
        const cp = text[i];
        if (cp >= 0x80) {
            i += 1;
            while (i < text.len and text[i] & 0xc0 == 0x80) i += 1;
            total += avg;
            continue;
        }
        i += 1;
        total += switch (cp) {
            'm' => row.m,
            'i', 'I', '!', '|', '.', ':', ';' => row.i,
            'l' => row.l,
            'w' => row.w,
            'W', 'M' => row.wide,
            ' ' => row.m * 0.28,
            else => avg,
        };
    }
    return total;
}

const ProbeBox = struct { width: f64, height: f64 };

/// This machine's Chrome, 114px, text "mmmmmmmmmmmlliii", the span parked offscreen.
/// A name absent from the table is not installed and falls through the stack.
/// An empty stack uses the default sans-serif face.
pub fn probeBox(text: []const u8, font_size: f64, family: []const u8) ?ProbeBox {
    if (font_size < 113.5 or font_size > 114.5) return null;
    if (!std.mem.eql(u8, text, "mmmmmmmmmmmlliii")) return null;
    var box = walkProbe(family);
    // Seed 0 keeps this machine's widths. Any other canvas seed is another device.
    if (probeScale()) |scale| {
        box.width *= scale;
        box.height *= scale;
    }
    return box;
}

fn probeScale() ?f64 {
    const snap = @import("fingerprint.zig").get() orelse return null;
    if (snap.raw.canvas_seed == 0) return null;
    // A couple of percent. Devices differ, and the width stays in the Windows range.
    const slot = snap.raw.canvas_seed % 400;
    var scale = 0.98 + @as(f64, @floatFromInt(slot)) * 0.0001;
    if (@abs(scale - 1.0) < 0.00005) scale += 0.004;
    return scale;
}

fn defaultProbe() ProbeBox {
    return .{ .width = 1320, .height = 165 };
}

fn walkProbe(family: []const u8) ProbeBox {
    var rest = stackBody(family);
    if (rest.len == 0) return defaultProbe();
    while (rest.len > 0) {
        const comma = std.mem.indexOfScalar(u8, rest, ',') orelse rest.len;
        const name = std.mem.trim(u8, rest[0..comma], " \t'\"");
        rest = if (comma == rest.len) rest[rest.len..] else skipSpace(rest[comma + 1 ..]);
        if (name.len == 0) continue;
        if (probeGeneric(name)) |box| return box;
        if (probeInstalled(name)) |box| return box;
    }
    return defaultProbe();
}

fn probeGeneric(name: []const u8) ?ProbeBox {
    if (eqlIgnoreCase(name, "sans-serif") or eqlIgnoreCase(name, "ui-sans-serif") or
        eqlIgnoreCase(name, "ui-serif") or eqlIgnoreCase(name, "ui-monospace") or
        eqlIgnoreCase(name, "ui-rounded"))
    {
        return defaultProbe();
    }
    if (eqlIgnoreCase(name, "serif")) return .{ .width = 1411, .height = 164 };
    if (eqlIgnoreCase(name, "monospace") or eqlIgnoreCase(name, "cursive")) return .{ .width = 912, .height = 130 };
    if (eqlIgnoreCase(name, "fantasy")) return .{ .width = 1123, .height = 139 };
    if (eqlIgnoreCase(name, "system-ui")) return .{ .width = 1327, .height = 145 };
    return null;
}

const ProbeFace = struct { name: []const u8, width: f64, height: f64 };

fn probeFaceShips(name: []const u8) bool {
    const snap = @import("fingerprint.zig").get() orelse return true;
    const platform = snap.str(.platform) orelse return true;
    if (std.mem.indexOf(u8, platform, "Linux") != null) return false;
    if (std.mem.indexOf(u8, platform, "Mac") != null) {
        if (std.mem.startsWith(u8, name, "helvetica")) return true;
        const mac = [_][]const u8{
            "arial",
            "arial black",
            "arial narrow",
            "comic sans ms",
            "courier",
            "courier new",
            "georgia",
            "impact",
            "tahoma",
            "times",
            "times new roman",
            "trebuchet ms",
            "verdana",
        };
        for (mac) |face| {
            if (eqlIgnoreCase(name, face)) return true;
        }
        return false;
    }
    return true;
}

fn probeInstalled(family: []const u8) ?ProbeBox {
    const rows = probe_faces;
    var lo: usize = 0;
    var hi: usize = rows.len;
    while (lo < hi) {
        const mid = (lo + hi) / 2;
        const cmp = orderIgnoreCase(family, rows[mid].name);
        if (cmp == .lt) {
            hi = mid;
        } else if (cmp == .gt) {
            lo = mid + 1;
        } else {
            if (!probeFaceShips(rows[mid].name)) return null;
            return .{ .width = rows[mid].width, .height = rows[mid].height };
        }
    }
    return null;
}

const probe_faces = [_]ProbeFace{
    .{ .name = "arial", .width = 1171, .height = 131 },
    .{ .name = "arial black", .width = 1444, .height = 160 },
    .{ .name = "arial narrow", .width = 1171, .height = 131 },
    .{ .name = "calibri", .width = 1133, .height = 140 },
    .{ .name = "cambria", .width = 1200, .height = 133 },
    .{ .name = "cambria math", .width = 1200, .height = 134 },
    .{ .name = "candara", .width = 1154, .height = 140 },
    .{ .name = "comic sans ms", .width = 1133, .height = 159 },
    .{ .name = "consolas", .width = 1003, .height = 134 },
    .{ .name = "constantia", .width = 1247, .height = 140 },
    .{ .name = "corbel", .width = 1171, .height = 140 },
    .{ .name = "courier", .width = 1008, .height = 130 },
    .{ .name = "courier new", .width = 1095, .height = 129 },
    .{ .name = "dengxian", .width = 1182, .height = 118 },
    .{ .name = "ebrima", .width = 1218, .height = 155 },
    .{ .name = "fangsong", .width = 912, .height = 130 },
    .{ .name = "franklin gothic medium", .width = 1231, .height = 129 },
    .{ .name = "gabriola", .width = 886, .height = 194 },
    .{ .name = "gadugi", .width = 1218, .height = 152 },
    .{ .name = "georgia", .width = 1270, .height = 130 },
    .{ .name = "helvetica", .width = 1196, .height = 131 },
    .{ .name = "helvetica neue lt pro 35 thin", .width = 864, .height = 128 },
    .{ .name = "impact", .width = 1123, .height = 139 },
    .{ .name = "ink free", .width = 1059, .height = 141 },
    .{ .name = "javanese text", .width = 1192, .height = 259 },
    .{ .name = "kaiti", .width = 912, .height = 130 },
    .{ .name = "leelawadee ui", .width = 1218, .height = 152 },
    .{ .name = "lg-fzkatong-m19-v2.2", .width = 1366, .height = 140 },
    .{ .name = "lucida console", .width = 1099, .height = 114 },
    .{ .name = "lucida sans unicode", .width = 1336, .height = 175 },
    .{ .name = "malgun gothic", .width = 1244, .height = 152 },
    .{ .name = "microsoft himalaya", .width = 759, .height = 114 },
    .{ .name = "microsoft jhenghei", .width = 1309, .height = 152 },
    .{ .name = "microsoft jhenghei ui", .width = 1309, .height = 145 },
    .{ .name = "microsoft new tai lue", .width = 1218, .height = 149 },
    .{ .name = "microsoft sans serif", .width = 1175, .height = 129 },
    .{ .name = "microsoft tai le", .width = 1218, .height = 145 },
    .{ .name = "microsoft yahei", .width = 1327, .height = 151 },
    .{ .name = "microsoft yahei ui", .width = 1327, .height = 145 },
    .{ .name = "microsoft yi baiti", .width = 877, .height = 117 },
    .{ .name = "mingliu-extb", .width = 912, .height = 137 },
    .{ .name = "mingliu_hkscs-extb", .width = 912, .height = 137 },
    .{ .name = "mongolian baiti", .width = 1134, .height = 131 },
    .{ .name = "ms gothic", .width = 912, .height = 114 },
    .{ .name = "ms pgothic", .width = 1041, .height = 114 },
    .{ .name = "ms ui gothic", .width = 1041, .height = 114 },
    .{ .name = "mv boli", .width = 1221, .height = 184 },
    .{ .name = "myanmar text", .width = 1218, .height = 212 },
    .{ .name = "nirmala ui", .width = 1218, .height = 152 },
    .{ .name = "nsimsun", .width = 912, .height = 130 },
    .{ .name = "palatino linotype", .width = 1273, .height = 154 },
    .{ .name = "pmingliu-extb", .width = 1066, .height = 137 },
    .{ .name = "segoe print", .width = 1453, .height = 201 },
    .{ .name = "segoe script", .width = 1513, .height = 180 },
    .{ .name = "segoe ui", .width = 1218, .height = 152 },
    .{ .name = "segoe ui emoji", .width = 1218, .height = 152 },
    .{ .name = "segoe ui historic", .width = 1218, .height = 152 },
    .{ .name = "segoe ui symbol", .width = 1218, .height = 152 },
    .{ .name = "simhei", .width = 912, .height = 130 },
    .{ .name = "simsun", .width = 912, .height = 130 },
    .{ .name = "simsun-extb", .width = 912, .height = 114 },
    .{ .name = "sitka text", .width = 1307, .height = 143 },
    .{ .name = "sylfaen", .width = 1192, .height = 150 },
    .{ .name = "tahoma", .width = 1184, .height = 138 },
    .{ .name = "times", .width = 1088, .height = 132 },
    .{ .name = "times new roman", .width = 1134, .height = 132 },
    .{ .name = "trebuchet ms", .width = 1206, .height = 132 },
    .{ .name = "verdana", .width = 1376, .height = 139 },
    .{ .name = "webdings", .width = 1270, .height = 114 },
    .{ .name = "wingdings", .width = 1632, .height = 126 },
    .{ .name = "yu gothic", .width = 1229, .height = 182 },
    .{ .name = "yu gothic ui", .width = 1218, .height = 152 },
};

test "qimei width follows the loaded profile" {
    const fp = @import("fingerprint.zig");
    const gpu = "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)";
    try fp.loadJson("{\"preset\":\"chrome-win\",\"canvasSeed\":0,\"webglRenderer\":\"" ++ gpu ++ "\",\"uaFullVersion\":\"155.0.8059.84\"}");
    defer fp.resetProcess();
    const captured = widthForFamily("qimei", 14, "14px Arial");
    try std.testing.expect(@abs(captured - 33.455) < 0.001);

    try fp.loadJson("{\"preset\":\"chrome-win\",\"canvasSeed\":11,\"webglRenderer\":\"" ++ gpu ++ "\",\"uaFullVersion\":\"153.0.8010.54\"}");
    const a = widthForFamily("qimei", 14, "14px Arial");
    const probe_a = probeBox("mmmmmmmmmmmlliii", 114, "Arial").?.width;
    try fp.loadJson("{\"preset\":\"chrome-win\",\"canvasSeed\":22,\"webglRenderer\":\"" ++ gpu ++ "\",\"uaFullVersion\":\"153.0.8010.54\"}");
    const b = widthForFamily("qimei", 14, "14px Arial");
    const probe_b = probeBox("mmmmmmmmmmmlliii", 114, "Arial").?.width;
    try std.testing.expect(a != b);
    try std.testing.expect(probe_a != probe_b);
    try std.testing.expect(probe_a != 1171);
    try std.testing.expect(a != captured);
}

test "chrome-win font list is sorted" {
    for (installed_fonts[1..], 0..) |row, i| {
        try std.testing.expect(orderIgnoreCase(installed_fonts[i].name, row.name) == .lt);
    }
    try std.testing.expect(isInstalledFamily("Arial"));
    try std.testing.expect(isInstalledFamily("times new roman"));
    try std.testing.expect(isInstalledFamily("sans-serif"));
    try std.testing.expect(!isInstalledFamily("DefinitelyNotAFont"));
    try std.testing.expect(familyScale("72px Times New Roman") < familyScale("72px Arial"));
    try std.testing.expectEqualStrings("Times New Roman", firstFamily("11pt \"Times New Roman\""));
    try std.testing.expectEqual(familyScale("Times New Roman"), familyScale("11pt \"Times New Roman\""));
    try std.testing.expectEqualStrings("Arial", firstFamily("italic bold 20px/1.5 Arial, sans-serif"));
    try std.testing.expectEqual(genericScale("serif"), familyScale("72px MissingFace"));
    try std.testing.expect(familyScale("Arial") != familyScale("mmllii"));
    // A stacked face must differ from the generic fallback, or font probes
    // treat an installed family as missing. JD's list includes SimHei.
    try std.testing.expect(familyScale("SimHei, monospace") != familyScale("monospace"));
    try std.testing.expect(familyScale("FangSong, monospace") != familyScale("monospace"));
    try std.testing.expect(familyScale("Arial, monospace") != familyScale("monospace"));
    try std.testing.expect(familyScale("Arial, serif") != familyScale("serif"));
    try std.testing.expectEqual(familyScale("monospace"), familyScale("DefinitelyNotAFont, monospace"));
    try std.testing.expect(familyScale("serif") != familyScale("sans-serif"));
    const probe = "mmmmmmmmmmmlliii";
    try std.testing.expectEqual(@as(f64, 1320), probeBox(probe, 114, "mmllii").?.width);
    try std.testing.expectEqual(@as(f64, 912), probeBox(probe, 114, "SimHei").?.width);
    try std.testing.expectEqual(@as(f64, 1171), probeBox(probe, 114, "Arial").?.width);
    try std.testing.expectEqual(@as(f64, 1327), probeBox(probe, 114, "Microsoft YaHei").?.width);
    try std.testing.expectEqual(@as(f64, 912), probeBox(probe, 114, "DefinitelyNotAFont, monospace").?.width);
    // The captured Chrome font probe names these families. Each width has to
    // differ from monospace, serif, and the default sans face or the name is dropped.
    try std.testing.expect(probeBox(probe, 114, "Helvetica Neue LT Pro 35 Thin, monospace").?.width != 912);
    try std.testing.expect(probeBox(probe, 114, "helvetica, sans-serif").?.width != 1320);
    try std.testing.expect(probeBox(probe, 114, "LG-FZKaTong-M19-V2.2, monospace").?.width != 912);
    try std.testing.expect(probeBox(probe, 114, "times, serif").?.width != 1411);
    try std.testing.expect(probeBox(probe, 114, "courier, monospace").?.width != 912);
    try std.testing.expectEqual(@as(f64, 1411), probeBox(probe, 114, "serif").?.width);
    try std.testing.expect(probeBox("qimei", 14, "Arial") == null);
    for (probe_faces[1..], 0..) |row, i| {
        try std.testing.expect(orderIgnoreCase(probe_faces[i].name, row.name) == .lt);
    }
}

test "72px font probe matches this chrome" {
    const fp = @import("fingerprint.zig");
    fp.resetProcess();
    const probe = "mmmmmmmmmmlli";
    try std.testing.expectApproxEqAbs(@as(f64, 648), widthForFamily(probe, 72, "72px Arial"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 620), widthForFamily(probe, 72, "Times New Roman"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 727), widthForFamily(probe, 72, "DefinitelyNotAFont"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 468), widthForFamily(probe, 72, "monospace"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 727), widthForFamily(probe, 72, "sans-serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 773), widthForFamily(probe, 72, "serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 760), widthForFamily(probe, 72, "Verdana"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 468), widthForFamily(probe, 72, "Fake, monospace"), 0.01);
    const mix = "mmMwWLli10Oo#@";
    try std.testing.expectApproxEqAbs(@as(f64, 504), widthForFamily(mix, 72, "monospace"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 677), widthForFamily(mix, 72, "sans-serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 713), widthForFamily(mix, 72, "serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 661), widthForFamily(mix, 72, "Arial"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 677), widthForFamily(mix, 72, "DefinitelyNotAFont"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 677), widthForFamily(mix, 72, "ui-serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 677), widthForFamily(mix, 72, "ui-sans-serif"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 677), widthForFamily(mix, 72, "ui-monospace"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 504), widthForFamily(mix, 72, "ui-serif, monospace"), 0.01);
    try std.testing.expectApproxEqAbs(@as(f64, 42), widthForFamily("qimei", 14, "14px Arial"), 0.01);
    for (chrome_72[1..], 0..) |row, i| {
        try std.testing.expect(orderIgnoreCase(chrome_72[i][0], row[0]) == .lt);
    }

    try fp.loadJson("{\"preset\":\"chrome-linux\"}");
    defer fp.resetProcess();
    try std.testing.expect(widthForFamily(probe, 72, "Arial") != 648);
}

test "linux chrome treats windows cjk faces as missing" {
    const fp = @import("fingerprint.zig");
    try fp.loadJson("{\"preset\":\"chrome-linux\"}");
    defer fp.resetProcess();
    const probe = "mmmmmmmmmmmlliii";
    const missing = probeBox(probe, 114, "mmllii").?.width;
    try std.testing.expectEqual(missing, probeBox(probe, 114, "Microsoft YaHei").?.width);
    try std.testing.expectEqual(missing, probeBox(probe, 114, "SimHei").?.width);
}

test "fallback metrics count utf-16 units and ignore combining marks" {
    try std.testing.expectEqual(@as(u32, 3), utf16Length("Aé界"));
    try std.testing.expectEqual(@as(u32, 2), utf16Length("🌍"));
    try std.testing.expectApproxEqAbs(@as(f64, 16), width("A\u{0301}界", 10), 0.0001);
    try std.testing.expectApproxEqAbs(@as(f64, 10), try substringWidth("A界", 1, 1, 10), 0.0001);
    try std.testing.expectApproxEqAbs(@as(f64, 10), try substringWidth("🌍", 0, 1, 10), 0.0001);
    try std.testing.expectApproxEqAbs(@as(f64, 10), try substringWidth("🌍", 1, 1, 10), 0.0001);
    try std.testing.expectApproxEqAbs(@as(f64, 0), try substringWidth("A界", 1, 0, 10), 0.0001);
    try std.testing.expectError(error.IndexSizeError, substringWidth("A", 2, 1, 10));
    try std.testing.expectError(error.IndexSizeError, substringWidth("A", 1, 0, 10));
    try std.testing.expectError(error.IndexSizeError, substringWidth("", 0, 0, 10));
}
