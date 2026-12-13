// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Seeded PNG for canvas.toDataURL. IHDR uses the real canvas size so collectors
// do not see a 1x1 stub for a 220x30 fingerprint canvas.

const std = @import("std");

const flate = std.compress.flate;
const Allocator = std.mem.Allocator;
const fingerprint = @import("fingerprint.zig");

const max_w: u32 = 512;
const max_h: u32 = 256;

pub fn fingerprintSeed(extra: u64) u64 {
    var seed = extra;
    if (fingerprint.get()) |snap| {
        if (snap.raw.canvas_seed != 0) seed ^= snap.raw.canvas_seed;
    }
    return if (seed == 0) 1 else seed;
}

/// Same pixels `encode` compresses into the PNG. Collectors that hash
/// `toDataURL` and `getImageData` must see one image, not two.
pub fn fillRgba(buf: []u8, width: u32, height: u32, seed: u64) void {
    const w = @max(1, @min(width, max_w));
    const h = @max(1, @min(height, max_h));
    var s = seed ^ (@as(u64, w) << 32) ^ h;
    var y: u32 = 0;
    while (y < h) : (y += 1) {
        var x: u32 = 0;
        while (x < w) : (x += 1) {
            s = splitmix(s);
            const o = (@as(usize, y) * @as(usize, w) + @as(usize, x)) * 4;
            if (o + 3 >= buf.len) return;
            const fy = @as(u8, @truncate(y *% 7));
            buf[o] = @truncate((s >> 16) +% fy);
            buf[o + 1] = @truncate((s >> 8) +% @as(u8, @truncate(x)));
            buf[o + 2] = @truncate(s +% fy);
            buf[o + 3] = 0xff;
        }
    }
}

/// Untouched canvas. Chrome's `toDataURL` is this transparent bitmap, not noise.
pub fn blankPng(allocator: Allocator, width: u32, height: u32) ![]u8 {
    const w = @max(1, @min(width, 4096));
    const h = @max(1, @min(height, 4096));
    const rgba = try allocator.alloc(u8, @as(usize, w) * @as(usize, h) * 4);
    defer allocator.free(rgba);
    @memset(rgba, 0);
    return encodeRgba(allocator, rgba, w, h);
}

pub fn blankDataUrl(allocator: Allocator, width: u32, height: u32) ![]const u8 {
    if (@import("measured_chrome.zig").blankDataUrl(allocator, width, height)) |url| return url;
    const png = try blankPng(allocator, width, height);
    defer allocator.free(png);
    return dataUrlFromPng(allocator, png);
}

pub fn dataUrl(allocator: Allocator, width: u32, height: u32, seed: u64) ![]const u8 {
    const png = try encode(allocator, width, height, seed);
    defer allocator.free(png);
    const encoder = std.base64.standard.Encoder;
    const n = encoder.calcSize(png.len);
    const out = try allocator.alloc(u8, "data:image/png;base64,".len + n);
    @memcpy(out[0.."data:image/png;base64,".len], "data:image/png;base64,");
    _ = encoder.encode(out["data:image/png;base64,".len..], png);
    return out;
}

pub fn encode(allocator: Allocator, width: u32, height: u32, seed: u64) ![]u8 {
    const w = @max(1, @min(width, max_w));
    const h = @max(1, @min(height, max_h));
    const rgba = try allocator.alloc(u8, @as(usize, w) * @as(usize, h) * 4);
    defer allocator.free(rgba);
    fillRgba(rgba, w, h, seed);
    return encodeRgba(allocator, rgba, w, h);
}

/// RGBA8 → PNG. `rgba.len` must be `width * height * 4`.
pub fn encodeRgba(allocator: Allocator, rgba: []const u8, width: u32, height: u32) ![]u8 {
    if (width == 0 or height == 0 or width > 4096 or height > 4096) return error.InvalidImageSize;
    const expected = @as(usize, width) * @as(usize, height) * 4;
    if (rgba.len < expected) return error.InvalidImageSize;

    var idat: std.Io.Writer.Allocating = .init(allocator);
    defer idat.deinit();
    try idat.ensureUnusedCapacity(256);
    const window = try allocator.alloc(u8, flate.max_window_len);
    defer allocator.free(window);
    {
        var c = try flate.Compress.init(&idat.writer, window, .zlib, .default);
        var row = try allocator.alloc(u8, 1 + @as(usize, width) * 4);
        defer allocator.free(row);
        row[0] = 0;
        for (0..height) |y| {
            const src = rgba[y * @as(usize, width) * 4 ..][0 .. @as(usize, width) * 4];
            @memcpy(row[1..], src);
            try c.writer.writeAll(row);
        }
        try c.finish();
    }
    const idat_bytes = idat.written();

    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);
    try out.appendSlice(allocator, &[_]u8{ 0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A });
    var ihdr: [13]u8 = undefined;
    std.mem.writeInt(u32, ihdr[0..4], width, .big);
    std.mem.writeInt(u32, ihdr[4..8], height, .big);
    ihdr[8] = 8;
    ihdr[9] = 6;
    ihdr[10] = 0;
    ihdr[11] = 0;
    ihdr[12] = 0;
    try writeChunk(&out, allocator, "IHDR", &ihdr);
    try writeChunk(&out, allocator, "IDAT", idat_bytes);
    try writeChunk(&out, allocator, "IEND", &.{});
    return out.toOwnedSlice(allocator);
}

pub fn dataUrlFromPng(allocator: Allocator, png: []const u8) ![]const u8 {
    const encoder = std.base64.standard.Encoder;
    const n = encoder.calcSize(png.len);
    const out = try allocator.alloc(u8, "data:image/png;base64,".len + n);
    @memcpy(out[0.."data:image/png;base64,".len], "data:image/png;base64,");
    _ = encoder.encode(out["data:image/png;base64,".len..], png);
    return out;
}

fn writeChunk(out: *std.ArrayList(u8), allocator: Allocator, tag: *const [4]u8, data: []const u8) !void {
    var len: [4]u8 = undefined;
    std.mem.writeInt(u32, &len, @intCast(data.len), .big);
    try out.appendSlice(allocator, &len);
    try out.appendSlice(allocator, tag);
    try out.appendSlice(allocator, data);
    var crc: u32 = 0xffffffff;
    for (tag) |b| crc = crc32(crc, b);
    for (data) |b| crc = crc32(crc, b);
    crc ^= 0xffffffff;
    var crc_bytes: [4]u8 = undefined;
    std.mem.writeInt(u32, &crc_bytes, crc, .big);
    try out.appendSlice(allocator, &crc_bytes);
}

fn crc32(crc: u32, b: u8) u32 {
    var c = crc ^ b;
    for (0..8) |_| {
        const mask: u32 = if (c & 1 == 1) 0xedb88320 else 0;
        c = (c >> 1) ^ mask;
    }
    return c;
}

fn splitmix(x: u64) u64 {
    const z = x +% 0x9e3779b97f4a7c15;
    var r = (z ^ (z >> 30)) *% 0xbf58476d1ce4e5b9;
    r = (r ^ (r >> 27)) *% 0x94d049bb133111eb;
    return r ^ (r >> 31);
}

test "canvas_png fillRgba is stable" {
    var a: [16]u8 = undefined;
    var b: [16]u8 = undefined;
    fillRgba(&a, 2, 2, 1);
    fillRgba(&b, 2, 2, 1);
    try std.testing.expect(std.mem.eql(u8, &a, &b));
    fillRgba(&b, 2, 2, 2);
    try std.testing.expect(!std.mem.eql(u8, &a, &b));
    try std.testing.expectEqual(@as(u8, 0xff), a[3]);
}

test "canvas_png encodeRgba header" {
    const px = [_]u8{ 10, 20, 30, 255 };
    const png = try encodeRgba(std.testing.allocator, &px, 1, 1);
    defer std.testing.allocator.free(png);
    try std.testing.expect(std.mem.startsWith(u8, png, "\x89PNG\r\n\x1a\n"));
    try std.testing.expectEqual(@as(u32, 1), std.mem.readInt(u32, png[16..20], .big));
}

test "canvas_png ihdr matches size" {
    const png = try encode(std.testing.allocator, 16, 8, 1);
    defer std.testing.allocator.free(png);
    try std.testing.expect(std.mem.startsWith(u8, png, "\x89PNG\r\n\x1a\n"));
    try std.testing.expectEqual(@as(u32, 16), std.mem.readInt(u32, png[16..20], .big));
    try std.testing.expectEqual(@as(u32, 8), std.mem.readInt(u32, png[20..24], .big));
    const a = try encode(std.testing.allocator, 16, 8, 1);
    defer std.testing.allocator.free(a);
    const b = try encode(std.testing.allocator, 16, 8, 2);
    defer std.testing.allocator.free(b);
    try std.testing.expect(!std.mem.eql(u8, a, b));
}
