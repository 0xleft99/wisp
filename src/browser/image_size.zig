// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Header-only image dimension probe. Used so HTMLImageElement.naturalWidth /
// naturalHeight match Chrome after a fetch, without a rasterizer.

const std = @import("std");

const Allocator = std.mem.Allocator;

pub const Size = struct { width: u32, height: u32 };

pub fn probe(bytes: []const u8) ?Size {
    if (bytes.len < 8) return null;
    if (std.mem.startsWith(u8, bytes, "\x89PNG\r\n\x1a\n")) return png(bytes);
    if (bytes[0] == 0xff and bytes[1] == 0xd8) return jpeg(bytes);
    if (std.mem.startsWith(u8, bytes, "GIF87a") or std.mem.startsWith(u8, bytes, "GIF89a")) return gif(bytes);
    if (bytes.len >= 16 and std.mem.startsWith(u8, bytes, "RIFF") and std.mem.eql(u8, bytes[8..12], "WEBP")) return webp(bytes);
    if (bytes.len >= 26 and bytes[0] == 'B' and bytes[1] == 'M') return bmp(bytes);
    return null;
}

pub const max_bytes: usize = 8 * 1024 * 1024;

pub fn fromDataUrl(src: []const u8) ?Size {
    const comma = std.mem.indexOfScalar(u8, src, ',') orelse return null;
    if (!std.mem.startsWith(u8, src, "data:")) return null;
    const payload = src[comma + 1 ..];
    const meta = src[5..comma];
    var buf: [4096]u8 = undefined;
    const decoded = if (std.mem.indexOf(u8, meta, ";base64") != null)
        decodeBase64(payload, &buf) orelse return null
    else
        payload;
    return probe(decoded);
}

pub const DataUrl = struct {
    bytes: []u8,
    mime: []const u8,
};

pub fn decodeDataUrl(allocator: Allocator, src: []const u8) ?DataUrl {
    if (!std.mem.startsWith(u8, src, "data:")) return null;
    const comma = std.mem.indexOfScalar(u8, src, ',') orelse return null;
    const meta = src[5..comma];
    const payload = src[comma + 1 ..];
    const mime_end = std.mem.indexOfScalar(u8, meta, ';') orelse meta.len;
    const mime_src = if (mime_end == 0) "text/plain" else meta[0..mime_end];
    const mime = allocator.dupe(u8, mime_src) catch return null;
    errdefer allocator.free(mime);

    const bytes = if (std.mem.indexOf(u8, meta, ";base64") != null) blk: {
        const decoder = std.base64.standard.Decoder;
        const n = decoder.calcSizeForSlice(payload) catch {
            allocator.free(mime);
            return null;
        };
        if (n == 0 or n > max_bytes) {
            allocator.free(mime);
            return null;
        }
        const buf = allocator.alloc(u8, n) catch {
            allocator.free(mime);
            return null;
        };
        decoder.decode(buf, payload) catch {
            allocator.free(buf);
            allocator.free(mime);
            return null;
        };
        break :blk buf;
    } else allocator.dupe(u8, payload) catch {
        allocator.free(mime);
        return null;
    };
    return .{ .bytes = bytes, .mime = mime };
}

pub fn sniffMime(bytes: []const u8) []const u8 {
    if (bytes.len >= 8 and std.mem.startsWith(u8, bytes, "\x89PNG\r\n\x1a\n")) return "image/png";
    if (bytes.len >= 3 and bytes[0] == 0xff and bytes[1] == 0xd8 and bytes[2] == 0xff) return "image/jpeg";
    if (bytes.len >= 6 and (std.mem.startsWith(u8, bytes, "GIF87a") or std.mem.startsWith(u8, bytes, "GIF89a"))) return "image/gif";
    if (bytes.len >= 12 and std.mem.startsWith(u8, bytes, "RIFF") and std.mem.eql(u8, bytes[8..12], "WEBP")) return "image/webp";
    if (bytes.len >= 2 and bytes[0] == 'B' and bytes[1] == 'M') return "image/bmp";
    if (bytes.len >= 4 and (std.mem.startsWith(u8, bytes, "<svg") or std.mem.startsWith(u8, bytes, "<?xml"))) return "image/svg+xml";
    return "application/octet-stream";
}

fn decodeBase64(src: []const u8, buf: []u8) ?[]const u8 {
    const decoder = std.base64.standard.Decoder;
    const n = decoder.calcSizeForSlice(src) catch return null;
    if (n > buf.len) return null;
    decoder.decode(buf[0..n], src) catch return null;
    return buf[0..n];
}

fn png(bytes: []const u8) ?Size {
    if (bytes.len < 24) return null;
    if (!std.mem.eql(u8, bytes[12..16], "IHDR")) return null;
    const w = std.mem.readInt(u32, bytes[16..20], .big);
    const h = std.mem.readInt(u32, bytes[20..24], .big);
    if (w == 0 or h == 0) return null;
    return .{ .width = w, .height = h };
}

fn gif(bytes: []const u8) ?Size {
    if (bytes.len < 10) return null;
    const w = std.mem.readInt(u16, bytes[6..8], .little);
    const h = std.mem.readInt(u16, bytes[8..10], .little);
    if (w == 0 or h == 0) return null;
    return .{ .width = w, .height = h };
}

fn bmp(bytes: []const u8) ?Size {
    const w = std.mem.readInt(i32, bytes[18..22], .little);
    const h = std.mem.readInt(i32, bytes[22..26], .little);
    if (w <= 0 or h == 0) return null;
    return .{ .width = @intCast(w), .height = @intCast(if (h < 0) -h else h) };
}

fn webp(bytes: []const u8) ?Size {
    if (bytes.len < 30) return null;
    const fourcc = bytes[12..16];
    if (std.mem.eql(u8, fourcc, "VP8 ")) {
        if (bytes.len < 30) return null;
        const w = std.mem.readInt(u16, bytes[26..28], .little) & 0x3fff;
        const h = std.mem.readInt(u16, bytes[28..30], .little) & 0x3fff;
        if (w == 0 or h == 0) return null;
        return .{ .width = w, .height = h };
    }
    if (std.mem.eql(u8, fourcc, "VP8L")) {
        if (bytes.len < 25) return null;
        const bits = std.mem.readInt(u32, bytes[21..25], .little);
        const w = (bits & 0x3fff) + 1;
        const h = ((bits >> 14) & 0x3fff) + 1;
        return .{ .width = w, .height = h };
    }
    if (std.mem.eql(u8, fourcc, "VP8X")) {
        if (bytes.len < 30) return null;
        const w = (@as(u32, bytes[24]) | (@as(u32, bytes[25]) << 8) | (@as(u32, bytes[26]) << 16)) + 1;
        const h = (@as(u32, bytes[27]) | (@as(u32, bytes[28]) << 8) | (@as(u32, bytes[29]) << 16)) + 1;
        return .{ .width = w, .height = h };
    }
    return null;
}

fn jpeg(bytes: []const u8) ?Size {
    var i: usize = 2;
    while (i + 8 < bytes.len) {
        if (bytes[i] != 0xff) {
            i += 1;
            continue;
        }
        const marker = bytes[i + 1];
        if (marker == 0xd8 or marker == 0xd9 or marker == 0x01 or (marker >= 0xd0 and marker <= 0xd7)) {
            i += 2;
            continue;
        }
        if (i + 4 > bytes.len) return null;
        const len = std.mem.readInt(u16, bytes[i + 2 .. i + 4][0..2], .big);
        if (len < 2) return null;
        // SOF0 / SOF1 / SOF2
        if (marker == 0xc0 or marker == 0xc1 or marker == 0xc2) {
            if (i + 9 > bytes.len) return null;
            const h = std.mem.readInt(u16, bytes[i + 5 .. i + 7][0..2], .big);
            const w = std.mem.readInt(u16, bytes[i + 7 .. i + 9][0..2], .big);
            if (w == 0 or h == 0) return null;
            return .{ .width = w, .height = h };
        }
        i += 2 + len;
    }
    return null;
}

test "image_size probes png jpeg gif" {
    const png_1x1 = [_]u8{
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89,
    };
    try std.testing.expectEqual(@as(u32, 1), probe(&png_1x1).?.width);
    try std.testing.expectEqual(@as(u32, 1), probe(&png_1x1).?.height);

    const gif_bytes = "GIF89a\x02\x00\x03\x00";
    try std.testing.expectEqual(@as(u32, 2), probe(gif_bytes).?.width);
    try std.testing.expectEqual(@as(u32, 3), probe(gif_bytes).?.height);

    // SOF0: 16x8
    const jpg = [_]u8{
        0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x08, 0x00, 0x10, 0x01, 0x11, 0x00,
    };
    try std.testing.expectEqual(@as(u32, 16), probe(&jpg).?.width);
    try std.testing.expectEqual(@as(u32, 8), probe(&jpg).?.height);

    try std.testing.expect(probe("xxxxxxxx") == null);
    const url = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";
    try std.testing.expectEqual(@as(u32, 1), fromDataUrl(url).?.width);
    const decoded = decodeDataUrl(std.testing.allocator, url).?;
    defer std.testing.allocator.free(decoded.bytes);
    defer std.testing.allocator.free(decoded.mime);
    try std.testing.expectEqualStrings("image/png", decoded.mime);
    try std.testing.expectEqual(@as(u32, 1), probe(decoded.bytes).?.width);
    try std.testing.expectEqualStrings("image/png", sniffMime(decoded.bytes));
}
