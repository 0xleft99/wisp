const std = @import("std");

const canvas_png = @import("canvas_png.zig");

const Allocator = std.mem.Allocator;

const LpRgba = extern struct {
    ptr: [*]u8 = undefined,
    len: usize = 0,
    width: u32 = 0,
    height: u32 = 0,
};

extern "c" fn lp_image_decode(ptr: [*]const u8, len: usize, out: *LpRgba) i32;
extern "c" fn lp_image_rgba_free(img: LpRgba) void;

pub const View = struct {
    rgba: []const u8,
    width: u32,
    height: u32,
};

pub const Decoded = struct {
    rgba: []u8,
    width: u32,
    height: u32,
    raw: LpRgba,

    pub fn deinit(self: Decoded) void {
        lp_image_rgba_free(self.raw);
    }
};

pub fn decode(bytes: []const u8) ?Decoded {
    if (bytes.len == 0) return null;
    var out: LpRgba = .{};
    if (lp_image_decode(bytes.ptr, bytes.len, &out) != 0) return null;
    if (out.len == 0 or out.width == 0 or out.height == 0) {
        lp_image_rgba_free(out);
        return null;
    }
    return .{
        .rgba = out.ptr[0..out.len],
        .width = out.width,
        .height = out.height,
        .raw = out,
    };
}

pub fn encodePng(allocator: Allocator, rgba: []const u8, width: u32, height: u32) ![]u8 {
    return canvas_png.encodeRgba(allocator, rgba, width, height);
}

/// Nearest-neighbor copy of `src` rect into `dst` rect. Rects are clipped.
pub fn blit(
    dst: []u8,
    dw: u32,
    dh: u32,
    src: []const u8,
    sw: u32,
    sh: u32,
    dx: i32,
    dy: i32,
    ddw: u32,
    ddh: u32,
    sx: u32,
    sy: u32,
    ssw: u32,
    ssh: u32,
) void {
    if (dw == 0 or dh == 0 or sw == 0 or sh == 0 or ddw == 0 or ddh == 0 or ssw == 0 or ssh == 0) return;
    const dst_need = @as(usize, dw) * @as(usize, dh) * 4;
    const src_need = @as(usize, sw) * @as(usize, sh) * 4;
    if (dst.len < dst_need or src.len < src_need) return;

    var y: u32 = 0;
    while (y < ddh) : (y += 1) {
        const dyi = dy + @as(i32, @intCast(y));
        if (dyi < 0 or dyi >= dh) continue;
        const src_y = sy + @as(u32, @intCast((@as(u64, y) * ssh) / ddh));
        if (src_y >= sh) continue;
        var x: u32 = 0;
        while (x < ddw) : (x += 1) {
            const dxi = dx + @as(i32, @intCast(x));
            if (dxi < 0 or dxi >= dw) continue;
            const src_x = sx + @as(u32, @intCast((@as(u64, x) * ssw) / ddw));
            if (src_x >= sw) continue;
            const di = (@as(usize, @intCast(dyi)) * dw + @as(usize, @intCast(dxi))) * 4;
            const si = (@as(usize, src_y) * sw + src_x) * 4;
            if (di + 4 > dst.len or si + 4 > src.len) continue;
            @memcpy(dst[di..][0..4], src[si..][0..4]);
        }
    }
}

pub fn putRgba(
    dst: []u8,
    dw: u32,
    dh: u32,
    src: []const u8,
    sw: u32,
    sh: u32,
    dx: i32,
    dy: i32,
) void {
    blit(dst, dw, dh, src, sw, sh, dx, dy, sw, sh, 0, 0, sw, sh);
}

test "image_pixels blit copies a pixel" {
    var dst = [_]u8{0} ** 16;
    const src = [_]u8{ 1, 2, 3, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
    blit(&dst, 2, 2, &src, 2, 2, 1, 1, 1, 1, 0, 0, 1, 1);
    try std.testing.expectEqual(@as(u8, 1), dst[12]);
    try std.testing.expectEqual(@as(u8, 2), dst[13]);
    try std.testing.expectEqual(@as(u8, 3), dst[14]);
}

test "image_pixels encodeRgba header" {
    var px = [_]u8{ 255, 0, 0, 255 };
    const png = try encodePng(std.testing.allocator, &px, 1, 1);
    defer std.testing.allocator.free(png);
    try std.testing.expect(std.mem.startsWith(u8, png, "\x89PNG\r\n\x1a\n"));
    try std.testing.expectEqual(@as(u32, 1), std.mem.readInt(u32, png[16..20], .big));
}
