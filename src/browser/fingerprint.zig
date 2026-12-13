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

//! Engine-level fingerprint overlay. Profile storage and canvas/WebGL noise
//! live in `src/rust/fingerprint`; this file is the Zig view that Navigator,
//! Screen, HTTP headers and CDP read.

const std = @import("std");
const lp = @import("lightpanda");

const Browser = @import("Browser.zig");

const log = lp.log;
const Allocator = std.mem.Allocator;

pub const UNSET_U32: u32 = std.math.maxInt(u32);
pub const UNSET_I32: i32 = std.math.minInt(i32);
pub const UNSET_U8: u8 = 255;

const MAX_LANGS = 8;
const MAX_BRANDS = 8;

const Str = extern struct {
    ptr: [*]const u8 = undefined,
    len: usize = 0,

    fn slice(self: Str) ?[]const u8 {
        if (self.len == 0 and @intFromPtr(self.ptr) == 0) return null;
        if (@intFromPtr(self.ptr) == 0) return null;
        return self.ptr[0..self.len];
    }
};

const CBrand = extern struct {
    brand: Str = .{},
    version: Str = .{},
};

const CSnapshot = extern struct {
    user_agent: Str = .{},
    platform: Str = .{},
    ua_platform: Str = .{},
    language: Str = .{},
    vendor: Str = .{},
    product: Str = .{},
    app_version: Str = .{},
    app_name: Str = .{},
    app_code_name: Str = .{},
    do_not_track: Str = .{},
    timezone: Str = .{},
    locale: Str = .{},
    accept_language: Str = .{},
    sec_ch_ua: Str = .{},
    sec_ch_ua_full: Str = .{},
    webgl_vendor: Str = .{},
    webgl_renderer: Str = .{},
    webgl_version: Str = .{},
    architecture: Str = .{},
    bitness: Str = .{},
    model: Str = .{},
    platform_version: Str = .{},
    ua_full_version: Str = .{},
    form_factor: Str = .{},
    orientation_type: Str = .{},
    canvas_data_url: Str = .{},
    canvas_png: Str = .{},
    vendor_sub: Str = .{},
    product_sub: Str = .{},

    languages: [MAX_LANGS]Str = [_]Str{.{}} ** MAX_LANGS,
    languages_len: u32 = 0,
    brands: [MAX_BRANDS]CBrand = [_]CBrand{.{}} ** MAX_BRANDS,
    brands_len: u32 = 0,

    hardware_concurrency: u32 = UNSET_U32,
    max_touch_points: u32 = UNSET_U32,
    screen_width: u32 = UNSET_U32,
    screen_height: u32 = UNSET_U32,
    avail_width: u32 = UNSET_U32,
    avail_height: u32 = UNSET_U32,
    color_depth: u32 = UNSET_U32,
    pixel_depth: u32 = UNSET_U32,
    viewport_width: u32 = UNSET_U32,
    viewport_height: u32 = UNSET_U32,
    screen_x: u32 = UNSET_U32,
    screen_y: u32 = UNSET_U32,
    outer_width: u32 = UNSET_U32,
    outer_height: u32 = UNSET_U32,
    canvas_noise: u32 = 0,
    orientation_angle: i32 = UNSET_I32,
    device_memory: f64 = std.math.nan(f64),
    device_scale_factor: f64 = std.math.nan(f64),
    latitude: f64 = std.math.nan(f64),
    longitude: f64 = std.math.nan(f64),
    accuracy: f64 = std.math.nan(f64),
    canvas_seed: u64 = 0,

    webdriver: u8 = UNSET_U8,
    cookie_enabled: u8 = UNSET_U8,
    on_line: u8 = UNSET_U8,
    global_privacy_control: u8 = UNSET_U8,
    mobile: u8 = UNSET_U8,
    wow64: u8 = UNSET_U8,
    has_geolocation: u8 = 0,
    pdf_viewer_enabled: u8 = UNSET_U8,
    connection_rtt: u32 = UNSET_U32,
    connection_downlink: f64 = std.math.nan(f64),
};

pub const Brand = struct {
    brand: []const u8,
    version: []const u8,
};

pub const Snapshot = struct {
    raw: CSnapshot = .{},
    langs: [MAX_LANGS][]const u8 = undefined,
    brand_list: [MAX_BRANDS]Brand = undefined,

    pub fn str(self: *const Snapshot, field: anytype) ?[]const u8 {
        return @field(self.raw, @tagName(field)).slice();
    }

    pub fn languages(self: *const Snapshot) []const []const u8 {
        return self.langs[0..self.raw.languages_len];
    }

    pub fn brands(self: *const Snapshot) []const Brand {
        return self.brand_list[0..self.raw.brands_len];
    }

    pub fn u32Val(self: *const Snapshot, field: anytype) ?u32 {
        const v = @field(self.raw, @tagName(field));
        return if (v == UNSET_U32) null else v;
    }

    pub fn i32Val(self: *const Snapshot, field: anytype) ?i32 {
        const v = @field(self.raw, @tagName(field));
        return if (v == UNSET_I32) null else v;
    }

    pub fn f64Val(self: *const Snapshot, field: anytype) ?f64 {
        const v = @field(self.raw, @tagName(field));
        return if (std.math.isNan(v)) null else v;
    }

    pub fn boolVal(self: *const Snapshot, field: anytype) ?bool {
        const v = @field(self.raw, @tagName(field));
        return switch (v) {
            0 => false,
            1 => true,
            else => null,
        };
    }
};

var cached: Snapshot = .{};
var applied_ua: bool = false;
var applied_hints: bool = false;
var applied_viewport: bool = false;
var applied_geo: bool = false;

extern "c" fn lp_fp_load_json(ptr: [*]const u8, len: usize) i32;
extern "c" fn lp_fp_merge_json(ptr: [*]const u8, len: usize) i32;
extern "c" fn lp_fp_clear() void;
extern "c" fn lp_fp_is_active() u8;
extern "c" fn lp_fp_snapshot(out: *CSnapshot) u8;
extern "c" fn lp_fp_noise_rgba(buf: [*]u8, len: usize, width: u32, height: u32) void;
extern "c" fn lp_fp_dump_json(out: [*]u8, cap: usize, written: *usize) i32;

pub fn isActive() bool {
    return lp_fp_is_active() != 0;
}

pub fn isChromeLike() bool {
    const snap = get() orelse return true;
    if (snap.str(.vendor)) |v| {
        if (std.mem.eql(u8, v, "Google Inc.")) return true;
    }
    if (snap.str(.user_agent)) |ua| {
        if (std.mem.indexOf(u8, ua, "Chrome/") != null) return true;
        if (std.mem.indexOf(u8, ua, "Lightpanda") != null) return true;
    }
    return true;
}

fn mapLoadRc(rc: i32) !void {
    switch (rc) {
        0 => {},
        -1 => return error.InvalidFingerprintJson,
        -2 => return error.UnknownFingerprintPreset,
        else => return error.FingerprintLoadFailed,
    }
}

pub fn loadJson(json: []const u8) !void {
    try mapLoadRc(lp_fp_load_json(json.ptr, json.len));
}

pub fn mergeJson(json: []const u8) !void {
    try mapLoadRc(lp_fp_merge_json(json.ptr, json.len));
}

pub fn loadFile(allocator: Allocator, path: []const u8) !void {
    const bytes = std.Io.Dir.cwd().readFileAllocOptions(lp.io, path, allocator, .limited(1024 * 1024), .of(u8), null) catch |err| {
        log.err(.browser, "fingerprint file", .{ .err = err, .path = path });
        return err;
    };
    defer allocator.free(bytes);
    try loadJson(bytes);
}

pub fn clear() void {
    lp_fp_clear();
}

/// Mobile Chrome exposes ontouch* and createEvent("TouchEvent").
/// A Windows desktop can still report maxTouchPoints > 0 and match
/// any-pointer:coarse, while ontouch* stays absent and createEvent throws.
/// Those two signals are separate; tying them together is what this machine's
/// Chrome does not do.
pub fn touchEventsEnabled() bool {
    const snap = get() orelse return false;
    return snap.raw.mobile == 1;
}

pub fn get() ?*const Snapshot {
    if (lp_fp_is_active() == 0) return null;
    var raw: CSnapshot = .{};
    if (lp_fp_snapshot(&raw) == 0) return null;
    cached.raw = raw;
    for (0..raw.languages_len) |i| {
        cached.langs[i] = raw.languages[i].slice() orelse "";
    }
    for (0..raw.brands_len) |i| {
        cached.brand_list[i] = .{
            .brand = raw.brands[i].brand.slice() orelse "",
            .version = raw.brands[i].version.slice() orelse "",
        };
    }
    return &cached;
}

pub fn apply(browser: *Browser) !void {
    unapply(browser);
    const snap = get() orelse return;

    if (snap.str(.user_agent)) |ua| {
        try browser.http_client.setUserAgentOverride(ua);
        applied_ua = true;
    }
    if (snap.str(.accept_language) != null or snap.str(.sec_ch_ua) != null) {
        try browser.http_client.setClientHintOverride(
            snap.str(.accept_language),
            snap.str(.sec_ch_ua),
            snap.str(.sec_ch_ua_full),
        );
        applied_hints = true;
    }
    try browser.http_client.setClientHintPlatform(
        if (snap.raw.mobile == 1) "?1" else "?0",
        snap.str(.ua_platform),
    );
    applied_hints = true;

    const vw = snap.u32Val(.viewport_width);
    const vh = snap.u32Val(.viewport_height);
    const scale = snap.f64Val(.device_scale_factor);
    if (vw != null or vh != null or scale != null) {
        const current = browser.getViewport();
        browser.setViewportOverride(.{
            .width = vw orelse current.width,
            .height = vh orelse current.height,
            .scale = if (scale) |s| @floatCast(s) else current.scale,
        });
        applied_viewport = true;
    }

    if (snap.raw.has_geolocation == 1) {
        browser.geolocation_override = .{
            .latitude = snap.raw.latitude,
            .longitude = snap.raw.longitude,
            .accuracy = if (std.math.isNan(snap.raw.accuracy)) 0 else snap.raw.accuracy,
        };
        applied_geo = true;
    }

    applyProcessTimezone();
    applyProcessLocale();
    @import("../network/TlsFingerprint.zig").applyHttp2(isChromeLike());
}

pub fn unapply(browser: *Browser) void {
    if (applied_ua) {
        browser.http_client.clearUserAgentOverride();
        applied_ua = false;
    }
    if (applied_hints) {
        browser.http_client.clearClientHintOverride();
        applied_hints = false;
    }
    if (applied_viewport) {
        browser.setViewportOverride(null);
        applied_viewport = false;
    }
    if (applied_geo) {
        browser.geolocation_override = null;
        applied_geo = false;
    }
}

pub fn resetProcess() void {
    clear();
    applied_ua = false;
    applied_hints = false;
    applied_viewport = false;
    applied_geo = false;
    @import("../network/TlsFingerprint.zig").applyHttp2(false);
}

pub fn timezoneId() ?[]const u8 {
    const snap = get() orelse return null;
    const tz = snap.str(.timezone) orelse return null;
    return if (tz.len == 0) null else tz;
}

pub fn localeId() ?[]const u8 {
    const snap = get() orelse return null;
    const loc = snap.str(.locale) orelse return null;
    return if (loc.len == 0) null else loc;
}

/// `Date#getTimezoneOffset` minutes (west of UTC) for the active profile.
pub fn timezoneOffsetMinutes() ?i32 {
    const tz = timezoneId() orelse return null;
    return offsetForIana(tz);
}

fn offsetForIana(tz: []const u8) i32 {
    const pairs = [_]struct { []const u8, i32 }{
        .{ "UTC", 0 },
        .{ "GMT", 0 },
        .{ "Etc/UTC", 0 },
        .{ "Etc/GMT", 0 },
        .{ "Asia/Shanghai", -480 },
        .{ "Asia/Chongqing", -480 },
        .{ "Asia/Harbin", -480 },
        .{ "Asia/Hong_Kong", -480 },
        .{ "Asia/Macau", -480 },
        .{ "Asia/Taipei", -480 },
        .{ "Asia/Singapore", -480 },
        .{ "Asia/Manila", -480 },
        .{ "Asia/Tokyo", -540 },
        .{ "Asia/Seoul", -540 },
        .{ "Asia/Kolkata", -330 },
        .{ "Asia/Bangkok", -420 },
        .{ "Asia/Jakarta", -420 },
        .{ "Asia/Dubai", -240 },
        .{ "Europe/London", 0 },
        .{ "Europe/Dublin", 0 },
        .{ "Europe/Paris", -60 },
        .{ "Europe/Berlin", -60 },
        .{ "Europe/Amsterdam", -60 },
        .{ "Europe/Rome", -60 },
        .{ "Europe/Madrid", -60 },
        .{ "Europe/Moscow", -180 },
        .{ "America/New_York", 300 },
        .{ "America/Chicago", 360 },
        .{ "America/Denver", 420 },
        .{ "America/Los_Angeles", 480 },
        .{ "America/Toronto", 300 },
        .{ "America/Sao_Paulo", 180 },
        .{ "America/Mexico_City", 360 },
        .{ "Australia/Sydney", -600 },
        .{ "Pacific/Auckland", -720 },
    };
    for (pairs) |pair| {
        if (std.mem.eql(u8, pair[0], tz)) return pair[1];
    }
    return 0;
}

fn timezoneSafe(tz: []const u8) bool {
    if (tz.len == 0 or tz.len > 64) return false;
    for (tz) |c| {
        const ok = (c >= 'A' and c <= 'Z') or (c >= 'a' and c <= 'z') or
            (c >= '0' and c <= '9') or c == '/' or c == '_' or c == '+' or c == '-';
        if (!ok) return false;
    }
    return true;
}

fn localeSafe(loc: []const u8) bool {
    if (loc.len == 0 or loc.len > 32) return false;
    for (loc) |c| {
        const ok = (c >= 'A' and c <= 'Z') or (c >= 'a' and c <= 'z') or
            (c >= '0' and c <= '9') or c == '-' or c == '_';
        if (!ok) return false;
    }
    return true;
}

/// Process TZ so V8/ICU `Date` / `Intl` stay native (`[native code]`).
/// A JS patch of `Date#getTimezoneOffset` is a GeeTest bot signal.
fn applyProcessTimezone() void {
    const tz = timezoneId() orelse return;
    if (!timezoneSafe(tz)) return;
    var buf: [96:0]u8 = undefined;
    if (tz.len >= buf.len) return;
    @memcpy(buf[0..tz.len], tz);
    buf[tz.len] = 0;
    _ = setenv("TZ", &buf, 1);
    tzset();
}

extern "c" fn setenv(name: [*:0]const u8, value: [*:0]const u8, overwrite: c_int) c_int;
extern "c" fn tzset() void;

fn applyProcessLocale() void {
    const loc = localeId() orelse return;
    if (!localeSafe(loc)) return;
    var lang: [40:0]u8 = undefined;
    // ICU reads LANG like zh_CN.UTF-8; profile locale is zh-CN.
    var i: usize = 0;
    for (loc) |c| {
        if (i + 1 >= lang.len) return;
        lang[i] = if (c == '-') '_' else c;
        i += 1;
    }
    const suffix = ".UTF-8";
    if (i + suffix.len >= lang.len) return;
    @memcpy(lang[i .. i + suffix.len], suffix);
    lang[i + suffix.len] = 0;
    _ = setenv("LANG", &lang, 1);
    _ = setenv("LC_ALL", &lang, 1);
}

/// Kept for callers; timezone is applied via `TZ` + ICU, not a document script.
pub fn timezoneCompatScript(_: []u8) ?[]const u8 {
    return null;
}

var mixed_url: [512]u8 = undefined;

extern "c" fn lp_fp_canvas_data_url_mixed(extra: u64, out: [*]u8, cap: usize, written: *usize) i32;

pub fn canvasDataUrlMixed(extra: u64) ?[]const u8 {
    var written: usize = 0;
    if (lp_fp_canvas_data_url_mixed(extra, &mixed_url, mixed_url.len, &written) != 0 or written == 0) {
        return canvasDataUrl();
    }
    return mixed_url[0..written];
}

pub fn hasCanvasNoise() bool {
    const snap = get() orelse return false;
    return snap.raw.canvas_noise > 0 and snap.raw.canvas_seed != 0;
}

pub fn noiseRgba(buf: []u8, width: u32, height: u32) void {
    if (buf.len == 0 or !hasCanvasNoise()) return;
    lp_fp_noise_rgba(buf.ptr, buf.len, width, height);
}

pub fn canvasDataUrl() ?[]const u8 {
    const snap = get() orelse return null;
    return snap.str(.canvas_data_url);
}

pub fn canvasPng() ?[]const u8 {
    const snap = get() orelse return null;
    return snap.str(.canvas_png);
}

pub fn dumpJson(allocator: Allocator) ![]u8 {
    var buf: [8192]u8 = undefined;
    var written: usize = 0;
    const rc = lp_fp_dump_json(&buf, buf.len, &written);
    if (rc != 0) return error.FingerprintDumpFailed;
    return allocator.dupe(u8, buf[0..written]);
}

test "fingerprint: preset overlay" {
    try loadJson("{\"preset\":\"chrome-win\",\"hardwareConcurrency\":16,\"language\":\"zh-CN\"}");
    defer resetProcess();

    const snap = get() orelse return error.FingerprintInactive;
    try std.testing.expect(std.mem.indexOf(u8, snap.str(.user_agent).?, "Mozilla/5.0") != null);
    try std.testing.expectEqual(@as(u32, 16), snap.u32Val(.hardware_concurrency).?);
    try std.testing.expectEqualStrings("zh-CN", snap.str(.language).?);
    try std.testing.expectEqualStrings("Win32", snap.str(.platform).?);
    try std.testing.expect(hasCanvasNoise());
    try std.testing.expect(isChromeLike());
}

test "fingerprint: timezone offset table" {
    try loadJson("{\"preset\":\"chrome-win\",\"timezone\":\"Asia/Shanghai\"}");
    defer resetProcess();
    try std.testing.expectEqualStrings("Asia/Shanghai", timezoneId().?);
    try std.testing.expectEqual(@as(i32, -480), timezoneOffsetMinutes().?);
    var buf: [1024]u8 = undefined;
    try std.testing.expect(timezoneCompatScript(&buf) == null);
}

test "fingerprint: unknown preset" {
    try std.testing.expectError(error.UnknownFingerprintPreset, loadJson("{\"preset\":\"netscape\"}"));
}

test "fingerprint: merge overlays without dropping ua" {
    try loadJson("{\"preset\":\"chrome-win\"}");
    defer resetProcess();
    try mergeJson("{\"hardwareConcurrency\":32}");
    const snap = get() orelse return error.FingerprintInactive;
    try std.testing.expectEqual(@as(u32, 32), snap.u32Val(.hardware_concurrency).?);
    try std.testing.expect(std.mem.indexOf(u8, snap.str(.user_agent).?, "Mozilla/5.0") != null);
}
