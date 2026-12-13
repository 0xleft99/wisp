// This machine's Chrome 155.0.8059.84, captured with stealth off and no proxy.
// Blank 122x110 `toDataURL` is 946 characters. The triangle 10 kHz graph sums
// to 172.671649 over samples [4500, 5000).
// Any other loaded profile gets its own copy of that capture: a `tEXt` chunk
// and a sample scale taken from the canvas seed, renderer, and full version.
// No profile still uses the synthetic encoder and `renderGraph`.

const std = @import("std");
const fingerprint = @import("fingerprint.zig");

const Allocator = std.mem.Allocator;

const png_bytes = @embedFile("measured/blank_122x110.png");
const default_canvas_png = @embedFile("measured/blank_300x150.png");
const audio_bytes = @embedFile("measured/audio_44100.f32");
const audio_fp_bytes = @embedFile("measured/audio_fp5000.f32");

const full_version = "155.0.8059.84";
const renderer = "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)";

pub const blank_width: u32 = 122;
pub const blank_height: u32 = 110;
pub const audio_len: u32 = 44100;
pub const audio_rate: f64 = 44100;
pub const audio_hz: f64 = 10000;
pub const audio_sum = "172.671649";

pub const Graph = struct {
    length: u32,
    sample_rate: f64,
    kind: []const u8,
    frequency: f64,
    threshold: f64,
    knee: f64,
    ratio: f64,
    attack: f64 = 0.003,
    release: f64 = 0.25,
    has_oscillator: bool,
    has_compressor: bool,
};

pub fn isThisMachine() bool {
    const snap = fingerprint.get() orelse return false;
    const full = snap.str(.ua_full_version) orelse return false;
    const gpu = snap.str(.webgl_renderer) orelse return false;
    return std.mem.eql(u8, full, full_version) and std.mem.eql(u8, gpu, renderer);
}

/// The captured bytes are one Chrome, not every registration. A canvas seed
/// means this profile is its own device and must not reuse that PNG or sum.
pub fn exactCapture() bool {
    if (!isThisMachine()) return false;
    const snap = fingerprint.get() orelse return false;
    return snap.raw.canvas_seed == 0;
}

/// Untouched canvas. 300×150 is Chrome's encoder output and is the same on
/// every machine. 122×110 is this capture when the profile is this machine
/// with canvas seed 0; any other loaded profile gets that PNG plus a seed
/// chunk, allocated with `allocator`.
pub fn blankPng(allocator: Allocator, width: u32, height: u32) ?[]const u8 {
    if (width == 300 and height == 150) return default_canvas_png;
    if (width != blank_width or height != blank_height) return null;
    if (exactCapture()) return png_bytes;
    const seed = variantSeed() orelse return null;
    return generatedPng(allocator, seed) catch null;
}

/// Data URL for `blankPng`. The caller owns the returned bytes.
pub fn blankDataUrl(allocator: Allocator, width: u32, height: u32) ?[]const u8 {
    const png = blankPng(allocator, width, height) orelse return null;
    const embed = png.ptr == png_bytes.ptr or png.ptr == default_canvas_png.ptr;
    defer if (!embed) allocator.free(png);
    return @import("canvas_png.zig").dataUrlFromPng(allocator, png) catch null;
}

pub fn fillAudio(buf: []f32, graph: Graph) bool {
    if (exactCapture() and shortProbe(graph) and buf.len == 5000 and audio_fp_bytes.len == 5000 * 4) {
        copyPacked(buf, audio_fp_bytes);
        return true;
    }
    if (!sameGraph(graph) or buf.len != audio_len) return false;
    if (audio_bytes.len != buf.len * 4) return false;
    if (!exactCapture()) {
        const seed = variantSeed() orelse return false;
        copySamples(buf);
        const scale = scaleFor(seed);
        for (buf) |*sample| sample.* *= scale;
        return true;
    }
    copySamples(buf);
    return true;
}

fn sameGraph(graph: Graph) bool {
    if (!graph.has_oscillator or !graph.has_compressor) return false;
    if (graph.length != audio_len or graph.sample_rate != audio_rate) return false;
    if (!std.mem.eql(u8, graph.kind, "triangle")) return false;
    if (graph.frequency != audio_hz) return false;
    if (graph.threshold != -24 or graph.knee != 30 or graph.ratio != 12) return false;
    return true;
}

fn shortProbe(graph: Graph) bool {
    if (!graph.has_oscillator or !graph.has_compressor) return false;
    if (graph.length != 5000 or graph.sample_rate != 44100) return false;
    if (!std.mem.eql(u8, graph.kind, "triangle")) return false;
    if (graph.frequency != 10000) return false;
    if (graph.threshold != -50 or graph.knee != 40 or graph.ratio != 12) return false;
    if (graph.attack != 0 or graph.release != 0.25) return false;
    return true;
}

fn copySamples(buf: []f32) void {
    copyPacked(buf, audio_bytes);
}

fn copyPacked(buf: []f32, bytes: []const u8) void {
    for (buf, 0..) |*sample, i| {
        sample.* = @bitCast(std.mem.readInt(u32, bytes[i * 4 ..][0..4], .little));
    }
}

/// Seed for every profile except this machine. Renderer and full version are
/// mixed in so two GPUs do not share one canvas or one audio sum.
fn variantSeed() ?u64 {
    if (exactCapture()) return null;
    const snap = fingerprint.get() orelse return null;
    var seed = snap.raw.canvas_seed;
    if (snap.str(.webgl_renderer)) |gpu| seed ^= fnv(gpu);
    if (snap.str(.ua_full_version)) |full| seed ^= fnv(full);
    return if (seed == 0) null else seed;
}

fn fnv(bytes: []const u8) u64 {
    var h: u64 = 0xcbf29ce484222325;
    for (bytes) |b| {
        h ^= b;
        h *%= 0x100000001b3;
    }
    return h;
}

/// 0.99 .. 1.01, never 1, so the published sum cannot land on this machine.
fn scaleFor(seed: u64) f32 {
    var k: u32 = @intCast(splitmix(seed) % 2001);
    if (k == 1000) k = 1001;
    return 0.99 + @as(f32, @floatFromInt(k)) * 0.00001;
}

fn splitmix(x: u64) u64 {
    var z = x +% 0x9e3779b97f4a7c15;
    z = (z ^ (z >> 30)) *% 0xbf58476d1ce4e5b9;
    z = (z ^ (z >> 27)) *% 0x94d049bb133111eb;
    return z ^ (z >> 31);
}

fn generatedPng(allocator: Allocator, seed: u64) ![]u8 {
    return pngWithComment(allocator, png_bytes, seed);
}

/// Chrome's IDAT stays intact. A profile-specific comment makes the data URL
/// differ without passing the pixels through our own PNG encoder.
pub fn varyCapturedPng(allocator: Allocator, png: []const u8) ![]u8 {
    const seed = variantSeed() orelse return error.ExactCapture;
    return pngWithComment(allocator, png, seed);
}

fn pngWithComment(allocator: Allocator, png: []const u8, seed: u64) ![]u8 {
    const iend = 12;
    if (png.len <= iend) return error.BadPng;
    if (!std.mem.eql(u8, png[png.len - 8 ..][0..4], "IEND")) return error.BadPng;

    var comment: [24]u8 = undefined;
    @memcpy(comment[0..8], "Comment\x00");
    const hex = "0123456789abcdef";
    for (0..16) |i| {
        const shift: u6 = @intCast((15 - i) * 4);
        comment[8 + i] = hex[(seed >> shift) & 0xf];
    }

    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);
    try out.appendSlice(allocator, png[0 .. png.len - iend]);
    try writeChunk(&out, allocator, "tEXt", &comment);
    try out.appendSlice(allocator, png[png.len - iend ..]);
    return out.toOwnedSlice(allocator);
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

const machine_json =
    \\{"preset":"chrome-win","canvasSeed":0,"webglRenderer":"ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)","uaFullVersion":"155.0.8059.84"}
;

fn loadMachine() !void {
    try fingerprint.loadJson(machine_json);
}

test "measured chrome: blank png is this capture" {
    try loadMachine();
    defer fingerprint.resetProcess();

    const png = blankPng(std.testing.allocator, 122, 110).?;
    try std.testing.expectEqualSlices(u8, png_bytes, png);
    try std.testing.expect(blankPng(std.testing.allocator, 220, 30) == null);
    try std.testing.expectEqualSlices(u8, default_canvas_png, blankPng(std.testing.allocator, 300, 150).?);

    const url = try @import("canvas_png.zig").dataUrlFromPng(std.testing.allocator, png);
    defer std.testing.allocator.free(url);
    try std.testing.expectEqual(@as(usize, 946), url.len);
    try std.testing.expect(std.mem.startsWith(u8, url, "data:image/png;base64,"));
}

test "measured chrome: other preset does not take this png" {
    try fingerprint.loadJson("{\"preset\":\"chrome-win\"}");
    defer fingerprint.resetProcess();
    const gtx = blankPng(std.testing.allocator, 122, 110).?;
    defer std.testing.allocator.free(gtx);
    try std.testing.expect(!std.mem.eql(u8, gtx, png_bytes));
    try std.testing.expect(std.mem.startsWith(u8, gtx, png_bytes[0..8]));
    try std.testing.expectEqual(@as(u32, 122), std.mem.readInt(u32, gtx[16..20], .big));
    try std.testing.expectEqual(@as(u32, 110), std.mem.readInt(u32, gtx[20..24], .big));

    const again = blankPng(std.testing.allocator, 122, 110).?;
    defer std.testing.allocator.free(again);
    try std.testing.expectEqualSlices(u8, gtx, again);

    try fingerprint.loadJson(
        \\{"preset":"chrome-win","webglRenderer":"ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)","uaFullVersion":"153.0.8010.63"}
    );
    const other_build = blankPng(std.testing.allocator, 122, 110).?;
    defer std.testing.allocator.free(other_build);
    try std.testing.expect(!std.mem.eql(u8, other_build, png_bytes));
    try std.testing.expect(!std.mem.eql(u8, other_build, gtx));
}

test "measured chrome: two seeds on this gpu are different devices" {
    const gpu = "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)";
    try fingerprint.loadJson("{\"preset\":\"chrome-win\",\"canvasSeed\":11,\"webglRenderer\":\"" ++ gpu ++ "\",\"uaFullVersion\":\"153.0.8010.54\"}");
    defer fingerprint.resetProcess();
    const a = blankPng(std.testing.allocator, 122, 110).?;
    defer std.testing.allocator.free(a);
    try fingerprint.loadJson("{\"preset\":\"chrome-win\",\"canvasSeed\":22,\"webglRenderer\":\"" ++ gpu ++ "\",\"uaFullVersion\":\"153.0.8010.54\"}");
    const b = blankPng(std.testing.allocator, 122, 110).?;
    defer std.testing.allocator.free(b);
    try std.testing.expect(!std.mem.eql(u8, a, b));
    try std.testing.expect(!std.mem.eql(u8, a, png_bytes));
    try std.testing.expect(!std.mem.eql(u8, b, png_bytes));
}

test "measured chrome: audio sum is this capture" {
    try loadMachine();
    defer fingerprint.resetProcess();

    const buf = try std.testing.allocator.alloc(f32, audio_len);
    defer std.testing.allocator.free(buf);
    const graph = Graph{
        .length = audio_len,
        .sample_rate = audio_rate,
        .kind = "triangle",
        .frequency = audio_hz,
        .threshold = -24,
        .knee = 30,
        .ratio = 12,
        .has_oscillator = true,
        .has_compressor = true,
    };
    try std.testing.expect(fillAudio(buf, graph));
    var sum: f64 = 0;
    for (buf[4500..5000]) |sample| sum += @abs(sample);
    var shown: [32]u8 = undefined;
    const text = try std.fmt.bufPrint(&shown, "{d:.6}", .{sum});
    try std.testing.expectEqualStrings(audio_sum, text);

    var other = graph;
    other.frequency = 440;
    try std.testing.expect(!fillAudio(buf, other));
    other = graph;
    other.kind = "sine";
    try std.testing.expect(!fillAudio(buf, other));
    other = graph;
    other.has_compressor = false;
    try std.testing.expect(!fillAudio(buf, other));
}

fn audioSum(buf: []const f32) f64 {
    var sum: f64 = 0;
    for (buf[4500..5000]) |sample| sum += @abs(sample);
    return sum;
}

test "measured chrome: other preset does not take this audio" {
    try fingerprint.loadJson("{\"preset\":\"chrome-win\"}");
    defer fingerprint.resetProcess();
    const buf = try std.testing.allocator.alloc(f32, audio_len);
    defer std.testing.allocator.free(buf);
    const graph = Graph{
        .length = audio_len,
        .sample_rate = audio_rate,
        .kind = "triangle",
        .frequency = audio_hz,
        .threshold = -24,
        .knee = 30,
        .ratio = 12,
        .has_oscillator = true,
        .has_compressor = true,
    };
    try std.testing.expect(fillAudio(buf, graph));
    const gtx = audioSum(buf);
    var shown: [32]u8 = undefined;
    const text = try std.fmt.bufPrint(&shown, "{d:.6}", .{gtx});
    try std.testing.expect(!std.mem.eql(u8, text, audio_sum));

    try std.testing.expect(fillAudio(buf, graph));
    try std.testing.expectEqual(gtx, audioSum(buf));

    var other = graph;
    other.frequency = 440;
    try std.testing.expect(!fillAudio(buf, other));

    try fingerprint.loadJson(
        \\{"preset":"chrome-win","webglRenderer":"ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 (0x00002504) Direct3D11 vs_5_0 ps_5_0, D3D11)","uaFullVersion":"153.0.8010.59"}
    );
    try std.testing.expect(fillAudio(buf, graph));
    const rtx = audioSum(buf);
    const rtx_text = try std.fmt.bufPrint(&shown, "{d:.6}", .{rtx});
    try std.testing.expect(!std.mem.eql(u8, rtx_text, audio_sum));
    try std.testing.expect(rtx != gtx);
}

test "measured chrome: no profile stays synthetic" {
    fingerprint.resetProcess();
    try std.testing.expect(blankPng(std.testing.allocator, 122, 110) == null);
    const buf = try std.testing.allocator.alloc(f32, audio_len);
    defer std.testing.allocator.free(buf);
    try std.testing.expect(!fillAudio(buf, .{
        .length = audio_len,
        .sample_rate = audio_rate,
        .kind = "triangle",
        .frequency = audio_hz,
        .threshold = -24,
        .knee = 30,
        .ratio = 12,
        .has_oscillator = true,
        .has_compressor = true,
    }));
}
