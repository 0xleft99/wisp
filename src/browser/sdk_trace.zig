// Process-wide probe sink used by the in-process SDK timeline.
// Default off: `ctx == null` makes every tap a no-op.

const std = @import("std");

pub const Kind = enum { get, call };
pub const Realm = enum { window, iframe, worker };

pub const EnvFn = *const fn (
    ctx: *anyopaque,
    api: []const u8,
    kind: Kind,
    args: ?[]const u8,
    value: []const u8,
    realm: Realm,
) void;

pub const ScriptFn = *const fn (
    ctx: *anyopaque,
    kind_tag: u8,
    url: []const u8,
    ok: bool,
    preview: []const u8,
) void;

pub const MediaTap = struct {
    kind: []const u8,
    source: []const u8,
    mime: []const u8,
    url: []const u8 = "",
    width: u32 = 0,
    height: u32 = 0,
    sample_rate: u32 = 0,
    channels: u32 = 0,
    samples: u32 = 0,
    http_id: u32 = 0,
    bytes: []const u8,
};

pub const MediaFn = *const fn (ctx: *anyopaque, info: MediaTap) void;

pub const StreamTap = struct {
    kind: []const u8,
    url: []const u8,
    phase: []const u8,
    data: []const u8 = "",
    event: []const u8 = "",
};

pub const StreamFn = *const fn (ctx: *anyopaque, info: StreamTap) void;

pub var ctx: ?*anyopaque = null;
pub var env_fn: ?EnvFn = null;
pub var tick: u32 = 0;
pub var script_fn: ?ScriptFn = null;
pub var media_fn: ?MediaFn = null;
pub var stream_fn: ?StreamFn = null;

pub fn enabled() bool {
    return ctx != null;
}

pub fn clear() void {
    ctx = null;
    env_fn = null;
    script_fn = null;
    media_fn = null;
    stream_fn = null;
}

var seq_api: [80]u8 = undefined;
var seq_len: usize = 0;
var seq_arg: [48]u8 = undefined;
var seq_arg_len: usize = 0;
var seq_val: [64]u8 = undefined;
var seq_val_len: usize = 0;

pub fn noteEnv(api: []const u8, kind: Kind, args: ?[]const u8, value: []const u8, realm: Realm) void {
    tick += 1;
    const arg = args orelse "";
    const alen = @min(arg.len, seq_arg.len);
    const vlen = @min(value.len, seq_val.len);
    const api_n = @min(api.len, seq_api.len);
    const same = api_n == seq_len and std.mem.eql(u8, seq_api[0..seq_len], api[0..api_n]) and alen == seq_arg_len and std.mem.eql(u8, seq_arg[0..alen], arg[0..alen]) and vlen == seq_val_len and std.mem.eql(u8, seq_val[0..vlen], value[0..vlen]);
    if (!same) {
        if (api_n > 0) std.mem.copyForwards(u8, seq_api[0..api_n], api[0..api_n]);
        seq_len = api_n;
        if (alen > 0) std.mem.copyForwards(u8, seq_arg[0..alen], arg[0..alen]);
        seq_arg_len = alen;
        if (vlen > 0) std.mem.copyForwards(u8, seq_val[0..vlen], value[0..vlen]);
        seq_val_len = vlen;
        // These taps run on every probe inside a request. Printing them
        // dominates a query that has to come back in a couple of seconds.
        if (std.c.getenv("EMS_SEQ") != null) {
            std.debug.print("EMS_SEQ {d} {s} {s} {s}\n", .{ tick, api[0..api_n], arg[0..alen], value[0..vlen] });
        }
    }
    const c = ctx orelse return;
    if (env_fn) |f| f(c, api, kind, args, value, realm);
}

pub fn noteScript(kind_tag: u8, url: []const u8, ok: bool, preview: []const u8) void {
    const c = ctx orelse return;
    if (script_fn) |f| f(c, kind_tag, url, ok, preview);
}

pub fn tapStr(comptime api: []const u8, value: []const u8) []const u8 {
    noteEnv(api, .get, null, value, .window);
    return value;
}

pub fn tapOptStr(comptime api: []const u8, value: ?[]const u8) ?[]const u8 {
    noteEnv(api, .get, null, value orelse "null", .window);
    return value;
}

pub fn tapBool(comptime api: []const u8, value: bool) bool {
    noteEnv(api, .get, null, if (value) "true" else "false", .window);
    return value;
}

pub fn tapU32(comptime api: []const u8, value: u32) u32 {
    var buf: [16]u8 = undefined;
    const s = std.fmt.bufPrint(&buf, "{d}", .{value}) catch "0";
    noteEnv(api, .get, null, s, .window);
    return value;
}

pub fn tapF64(comptime api: []const u8, value: f64) f64 {
    var buf: [32]u8 = undefined;
    const s = std.fmt.bufPrint(&buf, "{d}", .{value}) catch "0";
    noteEnv(api, .get, null, s, .window);
    return value;
}

pub fn tapCall(comptime api: []const u8, args: []const u8, value: []const u8) void {
    noteEnv(api, .call, args, value, .window);
}

pub fn tapMedia(info: MediaTap) void {
    const c = ctx orelse return;
    if (info.bytes.len == 0) return;
    if (media_fn) |f| f(c, info);
}

pub fn tapStream(info: StreamTap) void {
    const c = ctx orelse return;
    if (stream_fn) |f| f(c, info);
}

pub fn tapImage(source: []const u8, url: []const u8, mime: []const u8, width: u32, height: u32, bytes: []const u8) void {
    tapMedia(.{
        .kind = "image",
        .source = source,
        .mime = if (mime.len == 0) "image/png" else mime,
        .url = url,
        .width = width,
        .height = height,
        .bytes = bytes,
    });
}
