// Timeline store for the in-process C ABI. Owned by embed.Runtime.

const std = @import("std");
const lp = @import("lightpanda");

const Allocator = std.mem.Allocator;
const Notification = lp.Notification;

pub const max_http: usize = 256;
pub const max_env: usize = 512;
pub const max_scripts: usize = 256;
pub const max_failures: usize = 128;
pub const max_media: usize = 64;
pub const max_streams: usize = 256;
pub const max_stream_data: usize = 64 * 1024;
pub const max_body: usize = 256 * 1024;
pub const max_media_bytes: usize = 8 * 1024 * 1024;
pub const max_media_pulls: usize = 4;
pub const preview_len: usize = 120;

const Header = struct {
    name: []u8,
    value: []u8,
};

pub const HttpRec = struct {
    id: u32,
    method: []u8,
    url: []u8,
    resource: []u8,
    status: u16 = 0,
    req_headers: std.ArrayList(Header) = .empty,
    res_headers: std.ArrayList(Header) = .empty,
    req_body: ?[]u8 = null,
    res_body: std.ArrayList(u8) = .empty,
    res_truncated: bool = false,
    req_sha: ?[]u8 = null,
    res_sha: ?[]u8 = null,
    failed: bool = false,
    fail_msg: ?[]u8 = null,
};

pub const EnvRec = struct {
    api: []u8,
    kind: []const u8,
    args: ?[]u8 = null,
    value: []u8,
    realm: []const u8,
    count: u32 = 1,
};

pub const ScriptRec = struct {
    kind: []const u8,
    url: []u8,
    ok: bool,
    preview: []u8,
};

pub const FailRec = struct {
    kind: []const u8,
    message: []u8,
    url: ?[]u8 = null,
};

pub const StreamRec = struct {
    id: u32,
    kind: []u8,
    url: []u8,
    phase: []u8,
    data: []u8,
    event: []u8,
};

pub const MediaRec = struct {
    id: u32,
    kind: []const u8,
    source: []u8,
    mime: []u8,
    url: []u8,
    width: u32 = 0,
    height: u32 = 0,
    sample_rate: u32 = 0,
    channels: u32 = 0,
    samples: u32 = 0,
    http_id: u32 = 0,
    bytes: []u8,
    sha256: []u8,
    truncated: bool = false,
};

pub const State = struct {
    http: std.ArrayList(HttpRec) = .empty,
    env: std.ArrayList(EnvRec) = .empty,
    scripts: std.ArrayList(ScriptRec) = .empty,
    failures: std.ArrayList(FailRec) = .empty,
    media: std.ArrayList(MediaRec) = .empty,
    streams: std.ArrayList(StreamRec) = .empty,
    next_media_id: u32 = 1,
    next_stream_id: u32 = 1,
    on: bool = false,
};

fn dupe(allocator: Allocator, s: []const u8) ![]u8 {
    return allocator.dupe(u8, s);
}

fn sha256Hex(allocator: Allocator, bytes: []const u8) ![]u8 {
    var digest: [32]u8 = undefined;
    std.crypto.hash.sha2.Sha256.hash(bytes, &digest, .{});
    const hex = try allocator.alloc(u8, 64);
    const digits = "0123456789abcdef";
    for (digest, 0..) |b, i| {
        hex[i * 2] = digits[b >> 4];
        hex[i * 2 + 1] = digits[b & 15];
    }
    return hex;
}

fn isText(bytes: []const u8) bool {
    if (std.mem.indexOfScalar(u8, bytes, 0) != null) return false;
    return std.unicode.utf8ValidateSlice(bytes);
}

fn previewOf(allocator: Allocator, src: []const u8) ![]u8 {
    const n = @min(src.len, preview_len);
    return dupe(allocator, src[0..n]);
}

fn dropHeaderList(allocator: Allocator, list: *std.ArrayList(Header)) void {
    for (list.items) |h| {
        allocator.free(h.name);
        allocator.free(h.value);
    }
    list.deinit(allocator);
    list.* = .empty;
}

fn freeHttp(allocator: Allocator, rec: *HttpRec) void {
    allocator.free(rec.method);
    allocator.free(rec.url);
    allocator.free(rec.resource);
    dropHeaderList(allocator, &rec.req_headers);
    dropHeaderList(allocator, &rec.res_headers);
    if (rec.req_body) |b| allocator.free(b);
    rec.res_body.deinit(allocator);
    if (rec.req_sha) |s| allocator.free(s);
    if (rec.res_sha) |s| allocator.free(s);
    if (rec.fail_msg) |s| allocator.free(s);
}

pub fn freeStream(allocator: Allocator, rec: StreamRec) void {
    allocator.free(rec.kind);
    allocator.free(rec.url);
    allocator.free(rec.phase);
    allocator.free(rec.data);
    allocator.free(rec.event);
}

fn freeMedia(allocator: Allocator, rec: *MediaRec) void {
    allocator.free(rec.source);
    allocator.free(rec.mime);
    allocator.free(rec.url);
    allocator.free(rec.bytes);
    allocator.free(rec.sha256);
}

pub fn deinit(state: *State, allocator: Allocator) void {
    clear(state, allocator);
    state.http.deinit(allocator);
    state.env.deinit(allocator);
    state.scripts.deinit(allocator);
    state.failures.deinit(allocator);
    state.media.deinit(allocator);
    state.streams.deinit(allocator);
}

pub fn clear(state: *State, allocator: Allocator) void {
    for (state.http.items) |*rec| freeHttp(allocator, rec);
    state.http.clearRetainingCapacity();
    for (state.env.items) |e| {
        allocator.free(e.api);
        allocator.free(e.value);
        if (e.args) |a| allocator.free(a);
    }
    state.env.clearRetainingCapacity();
    for (state.scripts.items) |s| {
        allocator.free(s.url);
        allocator.free(s.preview);
    }
    state.scripts.clearRetainingCapacity();
    for (state.failures.items) |f| {
        allocator.free(f.message);
        if (f.url) |u| allocator.free(u);
    }
    state.failures.clearRetainingCapacity();
    for (state.media.items) |*m| freeMedia(allocator, m);
    state.media.clearRetainingCapacity();
    for (state.streams.items) |s| freeStream(allocator, s);
    state.streams.clearRetainingCapacity();
    state.next_media_id = 1;
    state.next_stream_id = 1;
}

fn findHttp(state: *State, id: u32) ?*HttpRec {
    for (state.http.items) |*rec| {
        if (rec.id == id) return rec;
    }
    return null;
}

fn evictHttp(state: *State, allocator: Allocator) void {
    if (state.http.items.len < max_http) return;
    var old = state.http.orderedRemove(0);
    freeHttp(allocator, &old);
}

fn copyHeaders(allocator: Allocator, dst: *std.ArrayList(Header), names_values: anytype) !void {
    dropHeaderList(allocator, dst);
    for (names_values) |h| {
        const name = dupe(allocator, h.name) catch continue;
        const value = dupe(allocator, h.value) catch {
            allocator.free(name);
            continue;
        };
        dst.append(allocator, .{ .name = name, .value = value }) catch {
            allocator.free(name);
            allocator.free(value);
        };
    }
}

pub fn onRequestStart(state: *State, allocator: Allocator, msg: *const Notification.RequestStart) void {
    const req = &msg.transfer.req;
    if (findHttp(state, msg.transfer.id)) |rec| {
        if (dupe(allocator, req.url)) |url| {
            allocator.free(rec.url);
            rec.url = url;
        } else |_| {}
        return;
    }
    evictHttp(state, allocator);
    const method = dupe(allocator, @tagName(req.method)) catch return;
    const url = dupe(allocator, req.url) catch {
        allocator.free(method);
        return;
    };
    const resource = dupe(allocator, @tagName(req.resource_type)) catch {
        allocator.free(method);
        allocator.free(url);
        return;
    };
    var rec = HttpRec{
        .id = msg.transfer.id,
        .method = method,
        .url = url,
        .resource = resource,
    };
    copyHeaders(allocator, &rec.req_headers, msg.transfer.req_headers.items) catch {};
    if (req.body) |body| {
        const keep = body[0..@min(body.len, max_body)];
        rec.req_body = dupe(allocator, keep) catch null;
        rec.req_sha = sha256Hex(allocator, body) catch null;
    }
    state.http.append(allocator, rec) catch {
        freeHttp(allocator, &rec);
    };
}

pub fn onResponseHeader(state: *State, allocator: Allocator, msg: *const Notification.ResponseHeaderDone) void {
    const rec = findHttp(state, msg.transfer.id) orelse return;
    if (msg.transfer.res.header) |h| rec.status = h.status;
    if (msg.transfer.res.headers.len > 0) {
        copyHeaders(allocator, &rec.res_headers, msg.transfer.res.headers) catch {};
    }
}

fn headerValue(list: []const Header, name: []const u8) ?[]const u8 {
    for (list) |h| {
        if (std.ascii.eqlIgnoreCase(h.name, name)) return h.value;
    }
    return null;
}

fn contentType(rec: *const HttpRec) []const u8 {
    const raw = headerValue(rec.res_headers.items, "content-type") orelse return "";
    const semi = std.mem.indexOfScalar(u8, raw, ';') orelse raw.len;
    return std.mem.trim(u8, raw[0..semi], &std.ascii.whitespace);
}

fn isMediaHttp(rec: *const HttpRec) bool {
    if (std.mem.eql(u8, rec.resource, "image") or std.mem.eql(u8, rec.resource, "media")) return true;
    if (lp.media_wav.looksLikeMedia(rec.url)) return true;
    const ct = contentType(rec);
    if (ct.len >= 6 and std.ascii.startsWithIgnoreCase(ct, "image/")) return true;
    if (ct.len >= 6 and std.ascii.startsWithIgnoreCase(ct, "audio/")) return true;
    if (ct.len >= 6 and std.ascii.startsWithIgnoreCase(ct, "video/")) return true;
    if (rec.res_body.items.len >= 12 and lp.media_wav.kindOf("", rec.res_body.items).len > 0) return true;
    return false;
}

fn bodyLimit(rec: *const HttpRec) usize {
    return if (isMediaHttp(rec)) max_media_bytes else max_body;
}

pub fn onResponseData(state: *State, allocator: Allocator, msg: *const Notification.ResponseData) void {
    const rec = findHttp(state, msg.transfer.id) orelse return;
    if (rec.res_truncated) return;
    const limit = bodyLimit(rec);
    const room = if (rec.res_body.items.len >= limit) 0 else limit - rec.res_body.items.len;
    if (room == 0) {
        rec.res_truncated = true;
        return;
    }
    const take = msg.data[0..@min(msg.data.len, room)];
    rec.res_body.appendSlice(allocator, take) catch return;
    if (take.len < msg.data.len) rec.res_truncated = true;
}

pub fn onRequestDone(state: *State, allocator: Allocator, msg: *const Notification.RequestDone) void {
    const rec = findHttp(state, msg.transfer.id) orelse return;
    if (rec.res_sha == null and rec.res_body.items.len > 0) {
        rec.res_sha = sha256Hex(allocator, rec.res_body.items) catch null;
    }
    if (state.on) promoteHttp(state, allocator, rec);
}

pub fn onRequestFail(state: *State, allocator: Allocator, msg: *const Notification.RequestFail) void {
    const rec = findHttp(state, msg.transfer.id) orelse return;
    rec.failed = true;
    const name = @errorName(msg.err);
    rec.fail_msg = dupe(allocator, name) catch null;
    addFailure(state, allocator, "http", name, rec.url);
    if (state.on) promoteHttp(state, allocator, rec);
}

pub fn addFailure(state: *State, allocator: Allocator, kind: []const u8, message: []const u8, url: ?[]const u8) void {
    if (state.failures.items.len >= max_failures) {
        const old = state.failures.orderedRemove(0);
        allocator.free(old.message);
        if (old.url) |u| allocator.free(u);
    }
    const msg = dupe(allocator, message) catch return;
    const u = if (url) |raw| dupe(allocator, raw) catch null else null;
    state.failures.append(allocator, .{
        .kind = kind,
        .message = msg,
        .url = u,
    }) catch {
        allocator.free(msg);
        if (u) |x| allocator.free(x);
    };
}

pub fn noteEnv(
    state: *State,
    allocator: Allocator,
    api: []const u8,
    kind: lp.sdk_trace.Kind,
    args: ?[]const u8,
    value: []const u8,
    realm: lp.sdk_trace.Realm,
) void {
    const kind_s: []const u8 = if (kind == .get) "get" else "call";
    const realm_s: []const u8 = switch (realm) {
        .window => "window",
        .iframe => "iframe",
        .worker => "worker",
    };
    for (state.env.items) |*e| {
        if (std.mem.eql(u8, e.api, api) and std.mem.eql(u8, e.kind, kind_s)) {
            e.count += 1;
            if (dupe(allocator, value)) |v| {
                allocator.free(e.value);
                e.value = v;
            } else |_| {}
            return;
        }
    }
    if (state.env.items.len >= max_env) {
        const old = state.env.orderedRemove(0);
        allocator.free(old.api);
        allocator.free(old.value);
        if (old.args) |a| allocator.free(a);
    }
    const api_d = dupe(allocator, api) catch return;
    const val_d = dupe(allocator, value) catch {
        allocator.free(api_d);
        return;
    };
    const args_d = if (args) |a| dupe(allocator, a) catch null else null;
    state.env.append(allocator, .{
        .api = api_d,
        .kind = kind_s,
        .args = args_d,
        .value = val_d,
        .realm = realm_s,
    }) catch {
        allocator.free(api_d);
        allocator.free(val_d);
        if (args_d) |a| allocator.free(a);
    };
}

pub fn noteStream(state: *State, allocator: Allocator, info: lp.sdk_trace.StreamTap) void {
    if (state.streams.items.len >= max_streams) {
        const old = state.streams.orderedRemove(0);
        freeStream(allocator, old);
    }
    const kind = dupe(allocator, info.kind) catch return;
    const url = dupe(allocator, info.url) catch {
        allocator.free(kind);
        return;
    };
    const phase = dupe(allocator, info.phase) catch {
        allocator.free(kind);
        allocator.free(url);
        return;
    };
    const keep = info.data[0..@min(info.data.len, max_stream_data)];
    const data = if (isText(keep))
        dupe(allocator, keep) catch {
            allocator.free(kind);
            allocator.free(url);
            allocator.free(phase);
            return;
        }
    else
        std.fmt.allocPrint(allocator, "(binary {d})", .{info.data.len}) catch {
            allocator.free(kind);
            allocator.free(url);
            allocator.free(phase);
            return;
        };
    const event = dupe(allocator, info.event) catch {
        allocator.free(kind);
        allocator.free(url);
        allocator.free(phase);
        allocator.free(data);
        return;
    };
    const id = state.next_stream_id;
    state.next_stream_id += 1;
    state.streams.append(allocator, .{
        .id = id,
        .kind = kind,
        .url = url,
        .phase = phase,
        .data = data,
        .event = event,
    }) catch {
        allocator.free(kind);
        allocator.free(url);
        allocator.free(phase);
        allocator.free(data);
        allocator.free(event);
    };
}

pub fn writeStreams(state: *const State, w: *std.Io.Writer) !void {
    try w.writeByte('[');
    for (state.streams.items, 0..) |s, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("{\"id\":");
        try w.print("{d}", .{s.id});
        try w.writeAll(",\"kind\":");
        try std.json.Stringify.value(s.kind, .{}, w);
        try w.writeAll(",\"url\":");
        try std.json.Stringify.value(s.url, .{}, w);
        try w.writeAll(",\"phase\":");
        try std.json.Stringify.value(s.phase, .{}, w);
        try w.writeAll(",\"data\":");
        try std.json.Stringify.value(s.data, .{}, w);
        try w.writeAll(",\"event\":");
        try std.json.Stringify.value(s.event, .{}, w);
        try w.writeByte('}');
    }
    try w.writeByte(']');
}

fn mimeOf(info: lp.sdk_trace.MediaTap) []const u8 {
    if (info.mime.len > 0) return info.mime;
    const sniffed = lp.media_wav.sniff(info.bytes);
    if (sniffed.len > 0) return sniffed;
    if (std.mem.eql(u8, info.kind, "audio")) return "audio/wav";
    if (std.mem.eql(u8, info.kind, "video")) return "video/mp4";
    return "application/octet-stream";
}

fn kindOf(info: lp.sdk_trace.MediaTap) []const u8 {
    const k = lp.media_wav.kindOf(info.mime, info.bytes);
    if (k.len > 0) return k;
    if (info.kind.len > 0) return info.kind;
    return "image";
}

pub fn noteMedia(state: *State, allocator: Allocator, info: lp.sdk_trace.MediaTap) void {
    if (!state.on or info.bytes.len == 0) return;
    const keep = info.bytes[0..@min(info.bytes.len, max_media_bytes)];
    const sha = sha256Hex(allocator, keep) catch return;
    for (state.media.items) |m| {
        if (std.mem.eql(u8, m.sha256, sha)) {
            allocator.free(sha);
            return;
        }
    }
    if (state.media.items.len >= max_media) {
        var old = state.media.orderedRemove(0);
        freeMedia(allocator, &old);
    }
    const source = dupe(allocator, info.source) catch {
        allocator.free(sha);
        return;
    };
    const mime = dupe(allocator, mimeOf(info)) catch {
        allocator.free(sha);
        allocator.free(source);
        return;
    };
    const url = dupe(allocator, info.url) catch {
        allocator.free(sha);
        allocator.free(source);
        allocator.free(mime);
        return;
    };
    const bytes = dupe(allocator, keep) catch {
        allocator.free(sha);
        allocator.free(source);
        allocator.free(mime);
        allocator.free(url);
        return;
    };
    const id = state.next_media_id;
    state.next_media_id += 1;
    state.media.append(allocator, .{
        .id = id,
        .kind = kindOf(info),
        .source = source,
        .mime = mime,
        .url = url,
        .width = info.width,
        .height = info.height,
        .sample_rate = info.sample_rate,
        .channels = info.channels,
        .samples = info.samples,
        .http_id = info.http_id,
        .bytes = bytes,
        .sha256 = sha,
        .truncated = info.bytes.len > keep.len or keep.len >= max_media_bytes,
    }) catch {
        allocator.free(sha);
        allocator.free(source);
        allocator.free(mime);
        allocator.free(url);
        allocator.free(bytes);
    };
}

fn promoteHttp(state: *State, allocator: Allocator, rec: *const HttpRec) void {
    if (rec.res_body.items.len == 0) return;
    const ct = contentType(rec);
    var kind = lp.media_wav.kindOf(ct, rec.res_body.items);
    if (kind.len == 0) kind = lp.media_wav.kindFromUrl(rec.url);
    if (kind.len == 0 and std.mem.eql(u8, rec.resource, "image")) kind = "image";
    if (kind.len == 0) return;
    var mime = if (ct.len > 0) ct else lp.media_wav.sniff(rec.res_body.items);
    if (mime.len == 0 or std.ascii.eqlIgnoreCase(mime, "application/octet-stream")) {
        const sniffed = lp.media_wav.sniff(rec.res_body.items);
        if (sniffed.len > 0) {
            mime = sniffed;
        } else if (std.mem.eql(u8, kind, "video")) {
            mime = "video/mp4";
        } else if (std.mem.eql(u8, kind, "audio")) {
            mime = "audio/mpeg";
        }
    }
    if (mime.len == 0) return;
    var width: u32 = 0;
    var height: u32 = 0;
    if (std.mem.eql(u8, kind, "image")) {
        if (lp.image_size.probe(rec.res_body.items)) |dim| {
            width = dim.width;
            height = dim.height;
        }
    }
    noteMedia(state, allocator, .{
        .kind = kind,
        .source = "http",
        .mime = mime,
        .url = rec.url,
        .width = width,
        .height = height,
        .http_id = rec.id,
        .bytes = rec.res_body.items,
    });
}

pub fn noteScript(state: *State, allocator: Allocator, kind_tag: u8, url: []const u8, ok: bool, preview: []const u8) void {
    if (state.scripts.items.len >= max_scripts) {
        const old = state.scripts.orderedRemove(0);
        allocator.free(old.url);
        allocator.free(old.preview);
    }
    const kind: []const u8 = switch (kind_tag) {
        1 => "external",
        2 => "inline",
        else => "eval",
    };
    const url_d = dupe(allocator, url) catch return;
    const prev = previewOf(allocator, preview) catch {
        allocator.free(url_d);
        return;
    };
    state.scripts.append(allocator, .{
        .kind = kind,
        .url = url_d,
        .ok = ok,
        .preview = prev,
    }) catch {
        allocator.free(url_d);
        allocator.free(prev);
    };
}

fn parseQuery(url: []const u8, w: *std.Io.Writer) !void {
    try w.writeByte('{');
    const qmark = std.mem.indexOfScalar(u8, url, '?') orelse {
        try w.writeByte('}');
        return;
    };
    var q = url[qmark + 1 ..];
    if (std.mem.indexOfScalar(u8, q, '#')) |hash| q = q[0..hash];
    var first = true;
    var it = std.mem.splitScalar(u8, q, '&');
    while (it.next()) |pair| {
        if (pair.len == 0) continue;
        const eq = std.mem.indexOfScalar(u8, pair, '=') orelse pair.len;
        const key = pair[0..eq];
        const val = if (eq < pair.len) pair[eq + 1 ..] else "";
        if (!first) try w.writeByte(',');
        first = false;
        try std.json.Stringify.value(key, .{}, w);
        try w.writeByte(':');
        try std.json.Stringify.value(val, .{}, w);
    }
    try w.writeByte('}');
}

fn writeHeaders(list: []const Header, w: *std.Io.Writer) !void {
    try w.writeByte('{');
    for (list, 0..) |h, i| {
        if (i > 0) try w.writeByte(',');
        try std.json.Stringify.value(h.name, .{}, w);
        try w.writeByte(':');
        try std.json.Stringify.value(h.value, .{}, w);
    }
    try w.writeByte('}');
}

fn writeBody(w: *std.Io.Writer, body: ?[]const u8, sha: ?[]const u8) !void {
    try w.writeAll("\"body\":");
    if (body) |b| {
        if (isText(b)) {
            try std.json.Stringify.value(b, .{}, w);
        } else {
            try w.writeAll("null");
        }
    } else {
        try w.writeAll("null");
    }
    try w.writeAll(",\"bodySha256\":");
    if (sha) |s| {
        try std.json.Stringify.value(s, .{}, w);
    } else {
        try w.writeAll("null");
    }
}

pub fn snapshotPage(state: *State, allocator: Allocator, frame: *lp.Frame) void {
    if (!state.on) return;
    promoteAllHttp(state, allocator);
    const blobs = lp.capture.collectMedia(allocator, frame) catch return;
    defer {
        for (blobs) |b| allocator.free(b.bytes);
        allocator.free(blobs);
    }
    for (blobs) |b| {
        noteMedia(state, allocator, .{
            .kind = b.kind,
            .source = b.source,
            .mime = b.mime,
            .url = b.url,
            .width = b.width,
            .height = b.height,
            .bytes = b.bytes,
        });
    }
    pullMissingMedia(state, allocator, frame);
}

pub fn hasPendingMedia(state: *const State) bool {
    for (state.http.items) |rec| {
        if (rec.failed or rec.status != 0) continue;
        if (lp.media_wav.looksLikeMedia(rec.url)) return true;
    }
    return false;
}

fn promoteAllHttp(state: *State, allocator: Allocator) void {
    var i: usize = 0;
    while (i < state.http.items.len) : (i += 1) {
        promoteHttp(state, allocator, &state.http.items[i]);
    }
}

fn hasMediaUrl(state: *const State, url: []const u8) bool {
    for (state.media.items) |m| {
        if (std.mem.eql(u8, m.url, url)) return true;
    }
    for (state.http.items) |rec| {
        if (std.mem.eql(u8, rec.url, url) and rec.res_body.items.len > 0) return true;
    }
    return false;
}

fn urlListed(urls: []const []const u8, url: []const u8) bool {
    for (urls) |u| {
        if (std.mem.eql(u8, u, url)) return true;
    }
    return false;
}

fn pushUrl(urls: *std.ArrayList([]const u8), allocator: Allocator, url: []const u8) void {
    if (url.len < 8 or !std.mem.startsWith(u8, url, "http")) return;
    if (!lp.media_wav.looksLikeMedia(url) and std.mem.indexOf(u8, url, ".mp4") == null and std.mem.indexOf(u8, url, ".m4s") == null) return;
    if (urlListed(urls.items, url)) return;
    urls.append(allocator, url) catch {};
}

fn pullMissingMedia(state: *State, allocator: Allocator, frame: *lp.Frame) void {
    var urls: std.ArrayList([]const u8) = .empty;
    defer urls.deinit(allocator);
    var owned: std.ArrayList([]u8) = .empty;
    defer {
        for (owned.items) |s| allocator.free(s);
        owned.deinit(allocator);
    }

    const list = lp.Selector.querySelectorAll(frame.document.asNode(), "video, audio, source", frame) catch null;
    if (list) |nodes| {
        defer nodes.deinit(frame._page);
        for (nodes._nodes) |node| {
            const el = node.is(lp.Element) orelse continue;
            const src = if (el.is(lp.Element.Html.Media)) |media|
                media.getSrc(frame) catch continue
            else if (el.is(lp.Element.Html.Source)) |source|
                source.getSrc(frame) catch continue
            else
                continue;
            pushUrl(&urls, allocator, src);
        }
    }

    for (state.http.items) |rec| {
        pushUrl(&urls, allocator, rec.url);
        if (rec.res_body.items.len > 0 and isText(rec.res_body.items)) {
            collectMediaUrls(allocator, rec.res_body.items, &urls, &owned);
        }
    }

    var pulled: usize = 0;
    for (urls.items) |url| {
        if (pulled >= max_media_pulls) break;
        if (hasMediaUrl(state, url)) continue;
        fetchMedia(state, allocator, frame, url);
        promoteAllHttp(state, allocator);
        pulled += 1;
    }
}

fn collectMediaUrls(allocator: Allocator, body: []const u8, urls: *std.ArrayList([]const u8), owned: *std.ArrayList([]u8)) void {
    var i: usize = 0;
    while (i + 8 < body.len) : (i += 1) {
        const http = std.mem.startsWith(u8, body[i..], "https:") or std.mem.startsWith(u8, body[i..], "http:");
        if (!http) continue;
        var j = i;
        while (j < body.len) : (j += 1) {
            const c = body[j];
            if (c == '"' or c == '\'' or c == '<' or c == ' ' or c == '\n' or c == '\r' or c == '\t') break;
        }
        const raw = body[i..j];
        if (unescapeJsonUrl(allocator, raw)) |got| {
            if (lp.media_wav.looksLikeMedia(got) or std.mem.indexOf(u8, got, ".mp4") != null or std.mem.indexOf(u8, got, ".m4s") != null) {
                if (!urlListed(urls.items, got)) {
                    urls.append(allocator, got) catch {
                        allocator.free(got);
                        i = j;
                        continue;
                    };
                    owned.append(allocator, got) catch {
                        _ = urls.pop();
                        allocator.free(got);
                    };
                } else {
                    allocator.free(got);
                }
            } else {
                allocator.free(got);
            }
        }
        i = j;
    }
}

fn unescapeJsonUrl(allocator: Allocator, raw: []const u8) ?[]u8 {
    var out: std.ArrayList(u8) = .empty;
    defer out.deinit(allocator);
    var i: usize = 0;
    while (i < raw.len) {
        if (raw[i] == '\\' and i + 1 < raw.len) {
            const n = raw[i + 1];
            if (n == '/' or n == '\\' or n == '"') {
                out.append(allocator, n) catch return null;
                i += 2;
                continue;
            }
            if (n == 'u' and i + 5 < raw.len) {
                const hex = raw[i + 2 .. i + 6];
                if (std.fmt.parseInt(u16, hex, 16)) |cp| {
                    if (cp < 128) {
                        out.append(allocator, @intCast(cp)) catch return null;
                        i += 6;
                        continue;
                    }
                } else |_| {}
            }
        }
        out.append(allocator, raw[i]) catch return null;
        i += 1;
    }
    return out.toOwnedSlice(allocator) catch null;
}

fn fetchMedia(state: *State, allocator: Allocator, frame: *lp.Frame, url: []const u8) void {
    const zurl = allocator.dupeZ(u8, url) catch return;
    defer allocator.free(zurl);
    const transfer = frame.newRequest(.{
        .url = zurl,
        .method = .GET,
        .origin = frame.origin,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .fetch,
        .timeout_ms = 25_000,
        .shutdown_callback = lp.HttpClient.noopShutdown,
    }) catch return;
    transfer.setHeader("Accept", "*/*", .{}) catch {};
    transfer.setHeader("Range", "bytes=0-8388607", .{}) catch {};
    frame.headersForRequest(transfer) catch {};
    const res = transfer.submitSync() catch return;
    defer if (res.arena) |arena| arena.release();
    if (res.body.items.len == 0) return;
    const kind = blk: {
        const from_bytes = lp.media_wav.kindOf("", res.body.items);
        if (from_bytes.len > 0) break :blk from_bytes;
        break :blk lp.media_wav.kindFromUrl(url);
    };
    if (kind.len == 0) return;
    var mime = lp.media_wav.sniff(res.body.items);
    if (mime.len == 0) {
        mime = if (std.mem.eql(u8, kind, "audio")) "audio/mpeg" else "video/mp4";
    }
    noteMedia(state, allocator, .{
        .kind = kind,
        .source = "http",
        .mime = mime,
        .url = url,
        .bytes = res.body.items,
    });
}

pub const DumpOpts = struct {
    embed_media: bool = true,
};

pub fn dump(state: *const State, w: *std.Io.Writer) !void {
    return dumpEx(state, w, .{});
}

pub fn dumpToDir(state: *const State, dir: []const u8) !void {
    std.Io.Dir.cwd().createDirPath(lp.io, dir) catch return error.WriteFailed;
    var media_dir_buf: [1024]u8 = undefined;
    const media_dir = std.fmt.bufPrint(&media_dir_buf, "{s}/media", .{dir}) catch return error.WriteFailed;
    std.Io.Dir.cwd().createDirPath(lp.io, media_dir) catch return error.WriteFailed;
    for (state.media.items) |m| {
        if (m.sha256.len == 0 or m.bytes.len == 0) continue;
        var path_buf: [1100]u8 = undefined;
        const path = std.fmt.bufPrint(&path_buf, "{s}/{s}", .{ media_dir, m.sha256 }) catch continue;
        std.Io.Dir.cwd().writeFile(lp.io, .{ .sub_path = path, .data = m.bytes }) catch return error.WriteFailed;
    }
    var json_path_buf: [1024]u8 = undefined;
    const json_path = std.fmt.bufPrint(&json_path_buf, "{s}/dump.json", .{dir}) catch return error.WriteFailed;
    var aw: std.Io.Writer.Allocating = .init(std.heap.c_allocator);
    defer aw.deinit();
    try dumpEx(state, &aw.writer, .{ .embed_media = false });
    std.Io.Dir.cwd().writeFile(lp.io, .{ .sub_path = json_path, .data = aw.written() }) catch return error.WriteFailed;
}

pub fn dumpEx(state: *const State, w: *std.Io.Writer, opts: DumpOpts) !void {
    try w.writeAll("{\n  \"http\": [");
    for (state.http.items, 0..) |rec, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("\n    {");
        try w.print("\"id\":{d},\"method\":", .{rec.id});
        try std.json.Stringify.value(rec.method, .{}, w);
        try w.writeAll(",\"url\":");
        try std.json.Stringify.value(rec.url, .{}, w);
        try w.writeAll(",\"status\":");
        try w.print("{d}", .{rec.status});
        if (rec.fail_msg) |err_name| {
            try w.writeAll(",\"error\":");
            try std.json.Stringify.value(err_name, .{}, w);
        }
        try w.writeAll(",\"type\":");
        try std.json.Stringify.value(rec.resource, .{}, w);
        try w.writeAll(",\"req\":{\"headers\":");
        try writeHeaders(rec.req_headers.items, w);
        try w.writeAll(",\"query\":");
        try parseQuery(rec.url, w);
        try w.writeByte(',');
        try writeBody(w, rec.req_body, rec.req_sha);
        try w.writeAll("},\"res\":{\"headers\":");
        try writeHeaders(rec.res_headers.items, w);
        try w.writeByte(',');
        const res_text: ?[]const u8 = if (rec.res_body.items.len > 0) rec.res_body.items else null;
        try writeBody(w, res_text, rec.res_sha);
        try w.writeAll("}}");
    }
    try w.writeAll("\n  ],\n  \"env\": [");
    for (state.env.items, 0..) |e, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("\n    {\"api\":");
        try std.json.Stringify.value(e.api, .{}, w);
        try w.writeAll(",\"kind\":");
        try std.json.Stringify.value(e.kind, .{}, w);
        try w.writeAll(",\"value\":");
        try std.json.Stringify.value(e.value, .{}, w);
        try w.writeAll(",\"realm\":");
        try std.json.Stringify.value(e.realm, .{}, w);
        try w.print(",\"count\":{d}", .{e.count});
        if (e.args) |a| {
            try w.writeAll(",\"args\":");
            try std.json.Stringify.value(a, .{}, w);
        }
        try w.writeByte('}');
    }
    try w.writeAll("\n  ],\n  \"scripts\": [");
    for (state.scripts.items, 0..) |s, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("\n    {\"kind\":");
        try std.json.Stringify.value(s.kind, .{}, w);
        try w.writeAll(",\"url\":");
        try std.json.Stringify.value(s.url, .{}, w);
        try w.writeAll(",\"ok\":");
        try w.writeAll(if (s.ok) "true" else "false");
        try w.writeAll(",\"preview\":");
        try std.json.Stringify.value(s.preview, .{}, w);
        try w.writeByte('}');
    }
    try w.writeAll("\n  ],\n  \"failures\": [");
    for (state.failures.items, 0..) |f, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("\n    {\"kind\":");
        try std.json.Stringify.value(f.kind, .{}, w);
        try w.writeAll(",\"message\":");
        try std.json.Stringify.value(f.message, .{}, w);
        try w.writeAll(",\"url\":");
        if (f.url) |u| {
            try std.json.Stringify.value(u, .{}, w);
        } else {
            try w.writeAll("null");
        }
        try w.writeByte('}');
    }
    try w.writeAll("\n  ],\n  \"media\": [");
    for (state.media.items, 0..) |m, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeAll("\n    {\"id\":");
        try w.print("{d}", .{m.id});
        try w.writeAll(",\"kind\":");
        try std.json.Stringify.value(m.kind, .{}, w);
        try w.writeAll(",\"source\":");
        try std.json.Stringify.value(m.source, .{}, w);
        try w.writeAll(",\"mime\":");
        try std.json.Stringify.value(m.mime, .{}, w);
        try w.writeAll(",\"url\":");
        try std.json.Stringify.value(m.url, .{}, w);
        try w.print(",\"width\":{d},\"height\":{d}", .{ m.width, m.height });
        try w.print(",\"sampleRate\":{d},\"channels\":{d},\"samples\":{d}", .{ m.sample_rate, m.channels, m.samples });
        if (m.http_id != 0) {
            try w.print(",\"httpId\":{d}", .{m.http_id});
        }
        try w.print(",\"bytes\":{d}", .{m.bytes.len});
        try w.writeAll(",\"sha256\":");
        try std.json.Stringify.value(m.sha256, .{}, w);
        try w.writeAll(",\"truncated\":");
        try w.writeAll(if (m.truncated) "true" else "false");
        if (m.sha256.len > 0) {
            try w.writeAll(",\"file\":\"media/");
            try w.writeAll(m.sha256);
            try w.writeByte('"');
        }
        if (opts.embed_media) {
            try w.writeAll(",\"data\":\"data:");
            try w.writeAll(m.mime);
            try w.writeAll(";base64,");
            var b64 = lp.Base64Writer.init(w, .standard);
            try b64.writer.writeAll(m.bytes);
            try b64.finish();
            try w.writeByte('"');
        }
        try w.writeByte('}');
    }
    try w.writeAll("\n  ],\n  \"streams\": ");
    try writeStreams(state, w);
    try w.writeAll("\n}\n");
}

const simple_body_cap: usize = 8192;

pub fn writeSimpleRequests(state: *const State, w: *std.Io.Writer) !void {
    try w.writeByte('[');
    for (state.http.items, 0..) |item, i| {
        if (i > 0) try w.writeByte(',');
        try writeSimpleRequest(item, w, false);
    }
    try w.writeByte(']');
}

pub fn writeOneRequest(state: *const State, id: u32, w: *std.Io.Writer) !void {
    for (state.http.items) |item| {
        if (item.id == id) {
            try writeSimpleRequest(item, w, true);
            return;
        }
    }
    return error.RequestNotFound;
}

fn writeSimpleRequest(item: HttpRec, w: *std.Io.Writer, force_detail: bool) !void {
    try w.writeAll("{\"id\":");
    try w.print("{d}", .{item.id});
    try w.writeAll(",\"method\":");
    try std.json.Stringify.value(item.method, .{}, w);
    try w.writeAll(",\"url\":");
    try std.json.Stringify.value(item.url, .{}, w);
    try w.writeAll(",\"type\":");
    try std.json.Stringify.value(item.resource, .{}, w);
    try w.writeAll(",\"status\":");
    try w.print("{d}", .{if (item.failed) @as(i32, -1) else @as(i32, item.status)});
    const detail = force_detail or std.mem.eql(u8, item.resource, "xhr") or std.mem.eql(u8, item.resource, "fetch");
    if (detail) {
        try w.writeAll(",\"reqHeaders\":");
        try writeHeaders(item.req_headers.items, w);
        try w.writeAll(",\"reqBody\":");
        try writeMaybeText(item.req_body, w, if (force_detail) max_body else simple_body_cap);
        try w.writeAll(",\"resHeaders\":");
        try writeHeaders(item.res_headers.items, w);
        try w.writeAll(",\"resBody\":");
        const res: ?[]const u8 = if (item.res_body.items.len > 0) item.res_body.items else null;
        try writeMaybeText(res, w, if (force_detail) max_body else simple_body_cap);
        if (item.res_body.items.len > 0 and item.res_body.items.len <= 64) {
            try w.writeAll(",\"resHex\":\"");
            try writeHex(item.res_body.items, w);
            try w.writeByte('"');
        }
    }
    try w.writeByte('}');
}

fn writeHex(bytes: []const u8, w: *std.Io.Writer) !void {
    const digits = "0123456789abcdef";
    for (bytes) |byte| {
        try w.writeByte(digits[byte >> 4]);
        try w.writeByte(digits[byte & 0x0f]);
    }
}

fn writeMaybeText(body: ?[]const u8, w: *std.Io.Writer, cap: usize) !void {
    if (body) |b| {
        if (isText(b)) {
            const n = @min(b.len, cap);
            try std.json.Stringify.value(b[0..n], .{}, w);
            return;
        }
    }
    try w.writeAll("null");
}
