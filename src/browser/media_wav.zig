const std = @import("std");

const Allocator = std.mem.Allocator;

/// 16-bit PCM mono WAV. Used so OfflineAudioContext buffers can be dumped.
pub fn encodePcm16(allocator: Allocator, samples: []const f32, sample_rate: u32) ![]u8 {
    const sr = if (sample_rate == 0) 44100 else sample_rate;
    const n: u32 = @intCast(@min(samples.len, 192_000));
    const data_bytes = n * 2;
    const out = try allocator.alloc(u8, 44 + data_bytes);
    writeHeader(out, sr, 1, n);
    var i: u32 = 0;
    while (i < n) : (i += 1) {
        const s = samples[i];
        const clipped = if (s > 1.0) 1.0 else if (s < -1.0) -1.0 else s;
        const pcm: i16 = @intFromFloat(clipped * 32767.0);
        std.mem.writeInt(i16, out[44 + i * 2 ..][0..2], pcm, .little);
    }
    return out;
}

fn writeHeader(out: []u8, sample_rate: u32, channels: u16, samples: u32) void {
    const data_bytes = samples * channels * 2;
    const riff_size = 36 + data_bytes;
    @memcpy(out[0..4], "RIFF");
    std.mem.writeInt(u32, out[4..8], riff_size, .little);
    @memcpy(out[8..12], "WAVE");
    @memcpy(out[12..16], "fmt ");
    std.mem.writeInt(u32, out[16..20], 16, .little);
    std.mem.writeInt(u16, out[20..22], 1, .little);
    std.mem.writeInt(u16, out[22..24], channels, .little);
    std.mem.writeInt(u32, out[24..28], sample_rate, .little);
    std.mem.writeInt(u32, out[28..32], sample_rate * channels * 2, .little);
    std.mem.writeInt(u16, out[32..34], channels * 2, .little);
    std.mem.writeInt(u16, out[34..36], 16, .little);
    @memcpy(out[36..40], "data");
    std.mem.writeInt(u32, out[40..44], data_bytes, .little);
}

pub fn sniff(bytes: []const u8) []const u8 {
    if (bytes.len >= 12 and std.mem.startsWith(u8, bytes, "RIFF") and std.mem.eql(u8, bytes[8..12], "WAVE")) {
        return "audio/wav";
    }
    if (bytes.len >= 12 and std.mem.startsWith(u8, bytes, "RIFF") and std.mem.eql(u8, bytes[8..12], "WEBP")) {
        return "image/webp";
    }
    if (bytes.len >= 12 and std.mem.startsWith(u8, bytes, "RIFF") and std.mem.eql(u8, bytes[8..12], "AVI ")) {
        return "video/x-msvideo";
    }
    if (bytes.len >= 8 and std.mem.startsWith(u8, bytes, "\x89PNG\r\n\x1a\n")) return "image/png";
    if (bytes.len >= 3 and bytes[0] == 0xff and bytes[1] == 0xd8 and bytes[2] == 0xff) return "image/jpeg";
    if (bytes.len >= 4 and bytes[0] == 0x1a and bytes[1] == 0x45 and bytes[2] == 0xdf and bytes[3] == 0xa3) {
        return "video/webm";
    }
    if (bytes.len >= 12 and std.mem.eql(u8, bytes[4..8], "ftyp")) return "video/mp4";
    if (bytes.len >= 3 and (std.mem.startsWith(u8, bytes, "ID3") or (bytes[0] == 0xff and (bytes[1] & 0xe0) == 0xe0))) {
        return "audio/mpeg";
    }
    if (bytes.len >= 4 and std.mem.startsWith(u8, bytes, "OggS")) return "application/ogg";
    if (bytes.len >= 4 and std.mem.startsWith(u8, bytes, "fLaC")) return "audio/flac";
    return "";
}

pub fn kindOf(mime: []const u8, bytes: []const u8) []const u8 {
    if (startsWithKind(mime, "image/")) return "image";
    if (startsWithKind(mime, "audio/")) return "audio";
    if (startsWithKind(mime, "video/")) return "video";
    const sniffed = sniff(bytes);
    if (startsWithKind(sniffed, "image/")) return "image";
    if (startsWithKind(sniffed, "audio/")) return "audio";
    if (startsWithKind(sniffed, "video/")) return "video";
    return "";
}

pub fn kindFromUrl(url: []const u8) []const u8 {
    const path = urlPath(url);
    if (hasExt(path, ".mp4") or hasExt(path, ".m4s") or hasExt(path, ".m4v") or
        hasExt(path, ".webm") or hasExt(path, ".flv") or hasExt(path, ".mov") or
        hasExt(path, ".mkv") or containsInsensitive(path, "/upgcxcode/") or
        containsInsensitive(path, "/upos-"))
        return "video";
    if (hasExt(path, ".mp3") or hasExt(path, ".m4a") or hasExt(path, ".aac") or
        hasExt(path, ".wav") or hasExt(path, ".ogg") or hasExt(path, ".flac") or
        hasExt(path, ".opus"))
        return "audio";
    return "";
}

pub fn looksLikeMedia(url: []const u8) bool {
    return kindFromUrl(url).len > 0;
}

fn urlPath(url: []const u8) []const u8 {
    const start = if (std.mem.indexOf(u8, url, "://")) |i| i + 3 else 0;
    const rest = url[start..];
    const path_start = std.mem.indexOfScalar(u8, rest, '/') orelse return rest;
    var path = rest[path_start..];
    if (std.mem.indexOfScalar(u8, path, '?')) |q| path = path[0..q];
    if (std.mem.indexOfScalar(u8, path, '#')) |h| path = path[0..h];
    return path;
}

fn hasExt(path: []const u8, ext: []const u8) bool {
    return path.len >= ext.len and std.ascii.eqlIgnoreCase(path[path.len - ext.len ..], ext);
}

fn containsInsensitive(hay: []const u8, needle: []const u8) bool {
    if (needle.len == 0 or hay.len < needle.len) return false;
    var i: usize = 0;
    while (i + needle.len <= hay.len) : (i += 1) {
        if (std.ascii.eqlIgnoreCase(hay[i..][0..needle.len], needle)) return true;
    }
    return false;
}

fn startsWithKind(mime: []const u8, prefix: []const u8) bool {
    return mime.len >= prefix.len and std.ascii.startsWithIgnoreCase(mime, prefix);
}

test "media_wav header and pcm" {
    const samples = [_]f32{ 0.0, 0.5, -0.5, 1.0 };
    const wav = try encodePcm16(std.testing.allocator, &samples, 44100);
    defer std.testing.allocator.free(wav);
    try std.testing.expectEqual(@as(usize, 52), wav.len);
    try std.testing.expectEqualStrings("RIFF", wav[0..4]);
    try std.testing.expectEqualStrings("WAVE", wav[8..12]);
    try std.testing.expectEqualStrings("audio/wav", sniff(wav));
    try std.testing.expectEqualStrings("audio", kindOf("audio/wav", wav));
    try std.testing.expectEqualStrings("video", kindFromUrl("https://cdn.example/upgcxcode/1/2/a-1-16.mp4?e=1"));
    try std.testing.expectEqualStrings("audio", kindFromUrl("https://cdn.example/a.m4a"));
    try std.testing.expect(looksLikeMedia("https://x/upos-sz/n.m4s"));
    try std.testing.expect(!looksLikeMedia("https://api.example/playurl?bvid=1"));
}
