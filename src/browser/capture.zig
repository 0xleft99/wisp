const std = @import("std");
const lp = @import("lightpanda");

const Frame = @import("Frame.zig");
const URL = @import("URL.zig");
const SelectorPath = @import("SelectorPath.zig");
const image_size = @import("image_size.zig");
const image_pixels = @import("image_pixels.zig");
const canvas_png = @import("canvas_png.zig");
const resource_load = @import("frame/resource_load.zig");

const Node = @import("webapi/Node.zig");
const Element = @import("webapi/Element.zig");
const Selector = @import("webapi/selector/Selector.zig");
const Image = @import("webapi/element/html/Image.zig");
const Canvas = @import("webapi/element/html/Canvas.zig");
const Media = @import("webapi/element/html/Media.zig");
const HtmlSource = @import("webapi/element/html/Source.zig");
const media_wav = @import("media_wav.zig");

const Allocator = std.mem.Allocator;

pub const Clip = struct {
    x: f32 = 0,
    y: f32 = 0,
    width: f32 = 0,
    height: f32 = 0,

    pub fn isSet(self: Clip) bool {
        return self.width > 0 and self.height > 0;
    }
};

const Row = struct {
    kind: []const u8,
    selector: []const u8,
    src: []const u8,
    id: []const u8,
    class: []const u8,
    alt: []const u8,
    mime: []const u8,
    hint: []const u8,
    score: u8,
    naturalWidth: u32,
    naturalHeight: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    bytes: usize,
    ready: bool,
};

const Source = struct {
    kind: []const u8,
    element: *Element,
    src: []const u8,
    mime: []const u8,
    bytes: ?[]const u8,
    rgba: ?[]const u8,
    natural_w: u32,
    natural_h: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
};

pub fn listJson(allocator: Allocator, frame: *Frame) ![]u8 {
    var rows: std.ArrayList(Row) = .empty;
    defer rows.deinit(allocator);

    const sources = try collect(allocator, frame, frame.document.asNode(), false);
    defer allocator.free(sources);

    var path = SelectorPath.init(allocator, frame);
    for (sources) |src| {
        const sel = path.build(src.element) catch null;
        const hint = classify(src);
        try rows.append(allocator, .{
            .kind = src.kind,
            .selector = sel orelse src.kind,
            .src = src.src,
            .id = src.element.getAttributeSafe(comptime .wrap("id")) orelse "",
            .class = src.element.getAttributeSafe(comptime .wrap("class")) orelse "",
            .alt = src.element.getAttributeSafe(comptime .wrap("alt")) orelse "",
            .mime = src.mime,
            .hint = hint.name,
            .score = hint.score,
            .naturalWidth = src.natural_w,
            .naturalHeight = src.natural_h,
            .x = src.x,
            .y = src.y,
            .width = src.w,
            .height = src.h,
            .bytes = if (src.bytes) |b| b.len else 0,
            .ready = src.bytes != null or src.rgba != null,
        });
    }

    var aw: std.Io.Writer.Allocating = .init(allocator);
    errdefer aw.deinit();
    try std.json.Stringify.value(rows.items, .{}, &aw.writer);
    return aw.toOwnedSlice();
}

pub const MediaOut = struct {
    kind: []const u8,
    source: []const u8,
    url: []const u8,
    mime: []const u8,
    width: u32,
    height: u32,
    bytes: []u8,
};

/// Page-owned image / canvas / audio / video bytes for the timeline dump.
pub fn collectMedia(allocator: Allocator, frame: *Frame) ![]MediaOut {
    const list = Selector.querySelectorAll(frame.document.asNode(), "img, canvas, video, audio", frame) catch
        try Selector.querySelectorAll(frame.document.asNode(), "img, canvas", frame);
    defer list.deinit(frame._page);
    var out: std.ArrayList(MediaOut) = .empty;
    errdefer {
        for (out.items) |m| allocator.free(m.bytes);
        out.deinit(allocator);
    }
    for (list._nodes) |node| {
        const el = node.is(Element) orelse continue;
        if (el.is(Image)) |img| {
            try pushImage(allocator, frame, img, &out);
            continue;
        }
        if (el.is(Canvas)) |canvas| {
            try pushCanvas(allocator, canvas, &out);
            continue;
        }
        if (el.is(Media)) |media| {
            try pushMedia(allocator, frame, media, &out);
        }
    }
    return out.toOwnedSlice(allocator);
}

fn pushImage(allocator: Allocator, frame: *Frame, img: *Image, out: *std.ArrayList(MediaOut)) !void {
    const bytes = img._bytes orelse return;
    if (bytes.len == 0) return;
    const mime = if (img._mime.len > 0) img._mime else image_size.sniffMime(bytes);
    try out.append(allocator, .{
        .kind = "image",
        .source = "img",
        .url = img.getSrc(frame) catch "",
        .mime = mime,
        .width = if (img._natural_w != 0) img._natural_w else img._rgba_w,
        .height = if (img._natural_h != 0) img._natural_h else img._rgba_h,
        .bytes = try allocator.dupe(u8, bytes),
    });
}

fn pushCanvas(allocator: Allocator, canvas: *Canvas, out: *std.ArrayList(MediaOut)) !void {
    const png = if (canvas.rasterRgba()) |pix|
        image_pixels.encodePng(allocator, pix.rgba, pix.width, pix.height) catch return
    else if (canvas.hasBitmap())
        canvas_png.encode(allocator, canvas.getWidth(), canvas.getHeight(), canvas_png.fingerprintSeed(canvas._draw_hash)) catch return
    else
        return;
    errdefer allocator.free(png);
    try out.append(allocator, .{
        .kind = "image",
        .source = "canvas",
        .url = "",
        .mime = "image/png",
        .width = canvas.getWidth(),
        .height = canvas.getHeight(),
        .bytes = png,
    });
}

fn pushMedia(allocator: Allocator, frame: *Frame, media: *Media, out: *std.ArrayList(MediaOut)) !void {
    const kind: []const u8 = switch (media._type) {
        .audio => "audio",
        .video => "video",
        .generic => "video",
    };
    if (media._bytes) |bytes| {
        if (bytes.len > 0) {
            const mime = if (media._mime.len > 0) media._mime else "application/octet-stream";
            try out.append(allocator, .{
                .kind = kind,
                .source = kind,
                .url = media.getSrc(frame) catch "",
                .mime = mime,
                .width = 0,
                .height = 0,
                .bytes = try allocator.dupe(u8, bytes),
            });
        }
    }
    if (media._type == .video) {
        const poster = media.asConstElement().getAttributeSafe(comptime .wrap("poster")) orelse "";
        if (poster.len > 0) {
            if (std.mem.startsWith(u8, poster, "data:")) {
                if (image_size.decodeDataUrl(allocator, poster)) |got| {
                    defer allocator.free(got.mime);
                    const dim = image_size.probe(got.bytes) orelse image_size.Size{ .width = 0, .height = 0 };
                    try out.append(allocator, .{
                        .kind = "image",
                        .source = "video.poster",
                        .url = poster,
                        .mime = image_size.sniffMime(got.bytes),
                        .width = dim.width,
                        .height = dim.height,
                        .bytes = got.bytes,
                    });
                }
            } else if (frame._page.image_store.get(poster)) |hit| {
                try out.append(allocator, .{
                    .kind = "image",
                    .source = "video.poster",
                    .url = poster,
                    .mime = hit.mime,
                    .width = hit.width,
                    .height = hit.height,
                    .bytes = try allocator.dupe(u8, hit.bytes),
                });
            }
        }
    }
}

/// Original bytes for an <img> (or cached background). Canvas is encoded PNG.
pub fn imageBytes(allocator: Allocator, frame: *Frame, selector: []const u8) ![]u8 {
    const el = (try Selector.querySelector(frame.document.asNode(), selector, frame)) orelse return error.NotFound;
    if (el.is(Image)) |img| {
        const bytes = img._bytes orelse return error.NoPixels;
        return allocator.dupe(u8, bytes);
    }
    if (el.is(Canvas)) |canvas| {
        const pix = canvas.rasterRgba() orelse return error.NoPixels;
        return image_pixels.encodePng(allocator, pix.rgba, pix.width, pix.height);
    }
    if (backgroundOf(el, frame)) |bg| {
        return allocator.dupe(u8, bg.bytes);
    }
    const sources = try collect(allocator, frame, el.asNode(), true);
    defer allocator.free(sources);
    if (sources.len == 1) {
        if (sources[0].bytes) |b| return allocator.dupe(u8, b);
        if (sources[0].rgba) |px| {
            return image_pixels.encodePng(allocator, px, sources[0].natural_w, sources[0].natural_h);
        }
    }
    return captureElementPng(allocator, frame, el, .{});
}

pub fn capturePng(allocator: Allocator, frame: *Frame, selector: ?[]const u8, clip: Clip) ![]u8 {
    if (selector) |sel| {
        if (sel.len > 0) {
            const el = (try Selector.querySelector(frame.document.asNode(), sel, frame)) orelse return error.NotFound;
            return captureElementPng(allocator, frame, el, clip);
        }
    }
    if (!clip.isSet()) return error.InvalidClip;
    return composite(
        allocator,
        frame,
        frame.document.asNode(),
        @as(f64, clip.x),
        @as(f64, clip.y),
        @as(f64, clip.width),
        @as(f64, clip.height),
    );
}

fn captureElementPng(allocator: Allocator, frame: *Frame, el: *Element, clip: Clip) ![]u8 {
    const rect = el.boundingClientRectValues(frame);
    if (el.is(Image)) |img| {
        if (!clip.isSet()) return pngFromImage(allocator, frame, img);
        if (img.decodedRgba(frame)) |pix| {
            return clipRgba(allocator, pix.rgba, pix.width, pix.height, clip, rect.width, rect.height);
        }
        return error.NoPixels;
    }
    if (el.is(Canvas)) |canvas| {
        const pix = canvas.rasterRgba() orelse return error.NoPixels;
        if (!clip.isSet()) {
            return image_pixels.encodePng(allocator, pix.rgba, pix.width, pix.height);
        }
        return clipRgba(allocator, pix.rgba, pix.width, pix.height, clip, rect.width, rect.height);
    }
    var ox = rect.x;
    var oy = rect.y;
    var ow = if (rect.width > 0) rect.width else 1;
    var oh = if (rect.height > 0) rect.height else 1;
    if (clip.isSet()) {
        ox += @as(f64, clip.x);
        oy += @as(f64, clip.y);
        ow = @as(f64, clip.width);
        oh = @as(f64, clip.height);
    }
    return composite(allocator, frame, el.asNode(), ox, oy, ow, oh);
}

fn clipRgba(allocator: Allocator, rgba: []const u8, nw: u32, nh: u32, clip: Clip, layout_w: f64, layout_h: f64) ![]u8 {
    const lw = if (layout_w > 0) layout_w else @as(f64, @floatFromInt(nw));
    const lh = if (layout_h > 0) layout_h else @as(f64, @floatFromInt(nh));
    const sx = @as(u32, @intFromFloat(@max(0, @as(f64, clip.x) * @as(f64, @floatFromInt(nw)) / lw)));
    const sy = @as(u32, @intFromFloat(@max(0, @as(f64, clip.y) * @as(f64, @floatFromInt(nh)) / lh)));
    const sw = @max(1, @as(u32, @intFromFloat(@max(1, @as(f64, clip.width) * @as(f64, @floatFromInt(nw)) / lw))));
    const sh = @max(1, @as(u32, @intFromFloat(@max(1, @as(f64, clip.height) * @as(f64, @floatFromInt(nh)) / lh))));
    const cw = @min(sw, nw -| sx);
    const ch = @min(sh, nh -| sy);
    if (cw == 0 or ch == 0) return error.NoPixels;
    const out = try allocator.alloc(u8, @as(usize, cw) * @as(usize, ch) * 4);
    @memset(out, 0);
    image_pixels.blit(out, cw, ch, rgba, nw, nh, 0, 0, cw, ch, sx, sy, cw, ch);
    defer allocator.free(out);
    return image_pixels.encodePng(allocator, out, cw, ch);
}

fn pngFromImage(allocator: Allocator, frame: *Frame, img: *Image) ![]u8 {
    if (img.decodedRgba(frame)) |pix| {
        return image_pixels.encodePng(allocator, pix.rgba, pix.width, pix.height);
    }
    const bytes = img._bytes orelse return error.NoPixels;
    if (std.mem.startsWith(u8, bytes, "\x89PNG\r\n\x1a\n")) {
        return allocator.dupe(u8, bytes);
    }
    return error.NoPixels;
}

fn composite(allocator: Allocator, frame: *Frame, root: *Node, x: f64, y: f64, w: f64, h: f64) ![]u8 {
    if (w <= 0 or h <= 0) return error.InvalidClip;
    const dw = @max(1, @min(4096, @as(u32, @intFromFloat(@ceil(w)))));
    const dh = @max(1, @min(4096, @as(u32, @intFromFloat(@ceil(h)))));
    const sources = try collect(allocator, frame, root, true);
    defer allocator.free(sources);
    const out = try allocator.alloc(u8, @as(usize, dw) * @as(usize, dh) * 4);
    defer allocator.free(out);
    @memset(out, 0);
    var painted: usize = 0;
    for (sources) |src| {
        const pix = src.rgba orelse continue;
        if (src.natural_w == 0 or src.natural_h == 0) continue;
        const ix = intersection(src.x, src.y, src.w, src.h, x, y, w, h) orelse continue;
        const dx = @as(i32, @intFromFloat(@floor(ix.x - x)));
        const dy = @as(i32, @intFromFloat(@floor(ix.y - y)));
        const ddw = @max(1, @as(u32, @intFromFloat(@ceil(ix.w))));
        const ddh = @max(1, @as(u32, @intFromFloat(@ceil(ix.h))));
        const sx = @as(u32, @intFromFloat(@max(0, (ix.x - src.x) * @as(f64, @floatFromInt(src.natural_w)) / @max(src.w, 1))));
        const sy = @as(u32, @intFromFloat(@max(0, (ix.y - src.y) * @as(f64, @floatFromInt(src.natural_h)) / @max(src.h, 1))));
        const ssw = @max(1, @as(u32, @intFromFloat(ix.w * @as(f64, @floatFromInt(src.natural_w)) / @max(src.w, 1))));
        const ssh = @max(1, @as(u32, @intFromFloat(ix.h * @as(f64, @floatFromInt(src.natural_h)) / @max(src.h, 1))));
        image_pixels.blit(out, dw, dh, pix, src.natural_w, src.natural_h, dx, dy, ddw, ddh, sx, sy, ssw, ssh);
        painted += 1;
    }
    if (painted == 0) return error.NoPixels;
    return image_pixels.encodePng(allocator, out, dw, dh);
}

fn intersection(ax: f64, ay: f64, aw: f64, ah: f64, bx: f64, by: f64, bw: f64, bh: f64) ?struct { x: f64, y: f64, w: f64, h: f64 } {
    const x1 = @max(ax, bx);
    const y1 = @max(ay, by);
    const x2 = @min(ax + aw, bx + bw);
    const y2 = @min(ay + ah, by + bh);
    if (x2 <= x1 or y2 <= y1) return null;
    return .{ .x = x1, .y = y1, .w = x2 - x1, .h = y2 - y1 };
}

fn collect(allocator: Allocator, frame: *Frame, root: *Node, decode: bool) ![]Source {
    const list = Selector.querySelectorAll(root, "img, canvas, [style]", frame) catch
        try Selector.querySelectorAll(root, "img, canvas", frame);
    return gather(allocator, frame, list, decode);
}

fn gather(allocator: Allocator, frame: *Frame, list: *Selector.List, decode: bool) ![]Source {
    defer list.deinit(frame._page);
    var out: std.ArrayList(Source) = .empty;
    errdefer out.deinit(allocator);
    for (list._nodes) |node| {
        const el = node.is(Element) orelse continue;
        if (el.is(Image)) |img| {
            const rect = el.boundingClientRectValues(frame);
            try out.append(allocator, .{
                .kind = "img",
                .element = el,
                .src = img.getSrc(frame) catch "",
                .mime = img._mime,
                .bytes = img._bytes,
                .rgba = if (decode) (if (img.decodedRgba(frame)) |p| p.rgba else null) else null,
                .natural_w = if (img._natural_w != 0) img._natural_w else img._rgba_w,
                .natural_h = if (img._natural_h != 0) img._natural_h else img._rgba_h,
                .x = rect.x,
                .y = rect.y,
                .w = if (rect.width > 0) rect.width else @floatFromInt(img._natural_w),
                .h = if (rect.height > 0) rect.height else @floatFromInt(img._natural_h),
            });
            continue;
        }
        if (el.is(Canvas)) |canvas| {
            const rect = el.boundingClientRectValues(frame);
            const pix = canvas.rasterRgba();
            try out.append(allocator, .{
                .kind = "canvas",
                .element = el,
                .src = "",
                .mime = if (pix != null) "image/png" else "",
                .bytes = null,
                .rgba = if (pix) |p| p.rgba else null,
                .natural_w = if (pix) |p| p.width else canvas.getWidth(),
                .natural_h = if (pix) |p| p.height else canvas.getHeight(),
                .x = rect.x,
                .y = rect.y,
                .w = if (rect.width > 0) rect.width else @floatFromInt(canvas.getWidth()),
                .h = if (rect.height > 0) rect.height else @floatFromInt(canvas.getHeight()),
            });
            continue;
        }
        if (backgroundOf(el, frame)) |bg| {
            const rect = el.boundingClientRectValues(frame);
            var rgba: ?[]const u8 = null;
            var nw = bg.width;
            var nh = bg.height;
            if (decode) {
                if (image_pixels.decode(bg.bytes)) |decoded| {
                    defer decoded.deinit();
                    rgba = frame._page.frame_arena.dupe(u8, decoded.rgba) catch null;
                    nw = decoded.width;
                    nh = decoded.height;
                }
            }
            try out.append(allocator, .{
                .kind = "background",
                .element = el,
                .src = bg.url,
                .mime = bg.mime,
                .bytes = bg.bytes,
                .rgba = rgba,
                .natural_w = nw,
                .natural_h = nh,
                .x = rect.x,
                .y = rect.y,
                .w = if (rect.width > 0) rect.width else @floatFromInt(nw),
                .h = if (rect.height > 0) rect.height else @floatFromInt(nh),
            });
        }
    }
    return out.toOwnedSlice(allocator);
}

const Bg = struct {
    url: []const u8,
    bytes: []const u8,
    mime: []const u8,
    width: u32,
    height: u32,
};

fn backgroundOf(el: *Element, frame: *Frame) ?Bg {
    const style = el.getAttributeSafe(comptime .wrap("style")) orelse return null;
    const raw = resource_load.cssUrl(style) orelse return null;
    resource_load.noteStyle(frame, style);
    const resolved = URL.resolve(frame._page.frame_arena, frame.base(), raw, .{ .encoding = frame.charset }) catch return null;
    const hit = frame._page.image_store.get(resolved) orelse frame._page.image_store.get(raw) orelse return null;
    return .{
        .url = resolved,
        .bytes = hit.bytes,
        .mime = hit.mime,
        .width = hit.width,
        .height = hit.height,
    };
}

fn classify(src: Source) struct { name: []const u8, score: u8 } {
    var score: u8 = 0;
    var name: []const u8 = "image";
    if (hayHas(src, &captcha_needles)) {
        name = "captcha";
        score += 50;
    }
    if (hayHas(src, &qr_needles)) {
        name = "qr";
        score += 45;
    }
    if (std.mem.eql(u8, src.kind, "canvas")) score += 10;
    if (src.natural_w >= 80 and src.natural_w <= 640 and src.natural_h >= 40 and src.natural_h <= 400) score += 20;
    if (src.bytes != null or src.rgba != null) score += 10;
    if (src.natural_w <= 2 and src.natural_h <= 2) score = 0;
    return .{ .name = name, .score = score };
}

const captcha_needles = [_][]const u8{
    "captcha", "verify",    "yidun", "geetest",      "recaptcha", "hcaptcha",
    "slide",   "puzzle",    "point", "intellisense", "nc-",       "aliyun",
    "warden",  "turnstile",
};

const qr_needles = [_][]const u8{ "qrcode", "qr-code", "qr_code", "barcode" };

fn hayHas(src: Source, needles: []const []const u8) bool {
    const id = src.element.getAttributeSafe(comptime .wrap("id")) orelse "";
    const class = src.element.getAttributeSafe(comptime .wrap("class")) orelse "";
    const alt = src.element.getAttributeSafe(comptime .wrap("alt")) orelse "";
    for (needles) |n| {
        if (containsInsensitive(src.src, n) or containsInsensitive(id, n) or
            containsInsensitive(class, n) or containsInsensitive(alt, n))
            return true;
    }
    return false;
}

pub const max_file_bytes: usize = 512 * 1024 * 1024;

const MediaRef = struct {
    kind: []const u8,
    url: []const u8,
    mime: []const u8,
    cached: ?[]const u8,
};

fn mediaKindOf(media: *const Media) []const u8 {
    return switch (media._type) {
        .audio => "audio",
        .video, .generic => "video",
    };
}

fn resolveMediaEl(frame: *Frame, el: *Element) ?MediaRef {
    if (el.is(Media)) |media| {
        return .{
            .kind = mediaKindOf(media),
            .url = media.getSrc(frame) catch "",
            .mime = media._mime,
            .cached = media._bytes,
        };
    }
    if (el.is(HtmlSource)) |source| {
        const url = source.getSrc(frame) catch "";
        var kind = media_wav.kindFromUrl(url);
        if (kind.len == 0) kind = "video";
        return .{
            .kind = kind,
            .url = url,
            .mime = "",
            .cached = null,
        };
    }
    return null;
}

fn findMedia(frame: *Frame, selector: []const u8) !MediaRef {
    const sel = if (selector.len == 0) "video, audio, source" else selector;
    const el = (try Selector.querySelector(frame.document.asNode(), sel, frame)) orelse return error.NotFound;
    return resolveMediaEl(frame, el) orelse return error.NotFound;
}

fn cachedMediaBytes(frame: *Frame, ref: MediaRef) ?[]const u8 {
    if (ref.cached) |b| {
        if (b.len > 0) return b;
    }
    if (ref.url.len > 0) {
        if (frame._page.image_store.get(ref.url)) |hit| {
            if (hit.bytes.len > 0) return hit.bytes;
        }
    }
    return null;
}

fn decodeDataMedia(allocator: Allocator, url: []const u8) ![]u8 {
    const got = image_size.decodeDataUrl(allocator, url) orelse return error.NoPixels;
    allocator.free(got.mime);
    return got.bytes;
}

pub const FetchOpts = struct {
    timeout_ms: u32 = 60_000,
    max_bytes: usize = 64 * 1024 * 1024,
};

/// GET `url` with the current frame's cookie jar, extra headers and Referer.
/// Caps at `max_file_bytes`. `data:` is decoded locally.
pub fn fetchUrl(allocator: Allocator, frame: *Frame, url: []const u8, opts: FetchOpts) ![]u8 {
    if (std.mem.startsWith(u8, url, "data:")) return decodeDataMedia(allocator, url);
    if (!std.mem.startsWith(u8, url, "http")) return error.InvalidUrl;
    const timeout = if (opts.timeout_ms == 0) 60_000 else opts.timeout_ms;
    const max_bytes = if (opts.max_bytes == 0) max_file_bytes else @min(opts.max_bytes, max_file_bytes);

    const hb = &frame._session.browser.http_client.heartbeat;
    hb.enterWait();
    defer hb.exitWait();

    const zurl = try allocator.dupeZ(u8, url);
    defer allocator.free(zurl);
    const transfer = frame.newRequest(.{
        .url = zurl,
        .method = .GET,
        .origin = frame.origin,
        .request_mode = .no_cors,
        .credentials_mode = .include,
        .resource_type = .fetch,
        .timeout_ms = timeout,
        .shutdown_callback = lp.HttpClient.noopShutdown,
    }) catch return error.FetchFailed;
    transfer.setHeader("Accept", "*/*", .{}) catch {};
    var range_buf: [48]u8 = undefined;
    const range = std.fmt.bufPrint(&range_buf, "bytes=0-{d}", .{max_bytes - 1}) catch "bytes=0-";
    transfer.setHeader("Range", range, .{}) catch {};
    frame.headersForRequest(transfer) catch {};
    const res = transfer.submitSync() catch return error.FetchFailed;
    defer if (res.arena) |arena| arena.release();
    if (res.body.items.len == 0) return error.NoPixels;
    const n = @min(res.body.items.len, max_bytes);
    return allocator.dupe(u8, res.body.items[0..n]);
}

pub fn downloadUrl(frame: *Frame, url: []const u8, path: []const u8, timeout_ms: u32) !void {
    const bytes = try fetchUrl(frame._session.browser.allocator, frame, url, .{
        .timeout_ms = if (timeout_ms == 0) 180_000 else timeout_ms,
        .max_bytes = max_file_bytes,
    });
    defer frame._session.browser.allocator.free(bytes);
    if (std.fs.path.dirname(path)) |dir| {
        if (dir.len > 0) std.Io.Dir.cwd().createDirPath(lp.io, dir) catch {};
    }
    std.Io.Dir.cwd().writeFile(lp.io, .{ .sub_path = path, .data = bytes }) catch return error.WriteFailed;
}

fn fetchMediaFile(allocator: Allocator, frame: *Frame, url: []const u8) ![]u8 {
    return fetchUrl(allocator, frame, url, .{ .timeout_ms = 180_000, .max_bytes = max_file_bytes }) catch |err| switch (err) {
        error.InvalidUrl => error.NoPixels,
        else => err,
    };
}

const MediaRow = struct {
    kind: []const u8,
    selector: []const u8,
    src: []const u8,
    mime: []const u8,
    bytes: usize,
    ready: bool,
};

pub fn listMediaJson(allocator: Allocator, frame: *Frame) ![]u8 {
    const list = Selector.querySelectorAll(frame.document.asNode(), "video, audio, source", frame) catch
        try Selector.querySelectorAll(frame.document.asNode(), "video, audio", frame);
    defer list.deinit(frame._page);
    var rows: std.ArrayList(MediaRow) = .empty;
    defer rows.deinit(allocator);
    var path = SelectorPath.init(allocator, frame);
    for (list._nodes) |node| {
        const el = node.is(Element) orelse continue;
        const ref = resolveMediaEl(frame, el) orelse continue;
        const sel = path.build(el) catch null;
        const cached = cachedMediaBytes(frame, ref);
        try rows.append(allocator, .{
            .kind = ref.kind,
            .selector = sel orelse ref.kind,
            .src = ref.url,
            .mime = ref.mime,
            .bytes = if (cached) |b| b.len else 0,
            .ready = cached != null,
        });
    }
    var aw: std.Io.Writer.Allocating = .init(allocator);
    errdefer aw.deinit();
    try std.json.Stringify.value(rows.items, .{}, &aw.writer);
    return aw.toOwnedSlice();
}

/// Bytes already on the media element (or its URL cache). Not the dump prefix.
pub fn mediaBytes(allocator: Allocator, frame: *Frame, selector: []const u8) ![]u8 {
    const ref = try findMedia(frame, selector);
    if (cachedMediaBytes(frame, ref)) |b| return allocator.dupe(u8, b);
    if (std.mem.startsWith(u8, ref.url, "data:")) return decodeDataMedia(allocator, ref.url);
    return error.NoPixels;
}

/// Complete file from `src` (capped at `max_file_bytes`). Does not go through dump.
pub fn mediaFile(allocator: Allocator, frame: *Frame, selector: []const u8) ![]u8 {
    const ref = try findMedia(frame, selector);
    if (ref.url.len == 0) {
        if (cachedMediaBytes(frame, ref)) |b| return allocator.dupe(u8, b);
        return error.NoPixels;
    }
    return fetchMediaFile(allocator, frame, ref.url);
}

fn containsInsensitive(hay: []const u8, needle: []const u8) bool {
    if (needle.len == 0 or hay.len < needle.len) return false;
    var i: usize = 0;
    while (i + needle.len <= hay.len) : (i += 1) {
        if (std.ascii.eqlIgnoreCase(hay[i..][0..needle.len], needle)) return true;
    }
    return false;
}

test "capture classify needles" {
    try std.testing.expect(containsInsensitive("yidun_bg-img", "yidun"));
    try std.testing.expect(containsInsensitive("QRCodeBox", "qrcode"));
    try std.testing.expect(!containsInsensitive("logo", "captcha"));
}

const testing = @import("../testing.zig");

const px_png =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

test "capture lists data-url img and exports current bytes" {
    defer testing.test_session.closeAllPages();
    const page = try testing.test_session.createPage();
    try page.navigate(
        "data:text/html,<!doctype html><img id=captcha class=yidun_bg-img alt=verify src='" ++ px_png ++ "'><canvas id=c width=2 height=2></canvas>",
        .{},
    );
    try testing.waitForFrame();
    const frame = page.frame().?;

    const json = try listJson(testing.arena_allocator, frame);
    try testing.expect(std.mem.indexOf(u8, json, "\"kind\":\"img\"") != null);
    try testing.expect(std.mem.indexOf(u8, json, "\"hint\":\"captcha\"") != null);
    try testing.expect(std.mem.indexOf(u8, json, "\"ready\":true") != null);

    const raw = try imageBytes(testing.arena_allocator, frame, "#captcha");
    try testing.expect(std.mem.startsWith(u8, raw, "\x89PNG\r\n\x1a\n"));

    const shot = try capturePng(testing.arena_allocator, frame, "#captcha", .{});
    try testing.expect(std.mem.startsWith(u8, shot, "\x89PNG\r\n\x1a\n"));

    const el = (try Selector.querySelector(frame.document.asNode(), "#c", frame)).?;
    const canvas = el.is(Canvas).?;
    const pix = try canvas.ensureRaster(frame._page.frame_arena);
    pix[0] = 255;
    pix[1] = 0;
    pix[2] = 0;
    pix[3] = 255;
    canvas._has_raster = true;
    const canvas_shot = try capturePng(testing.arena_allocator, frame, "#c", .{});
    try testing.expect(std.mem.startsWith(u8, canvas_shot, "\x89PNG\r\n\x1a\n"));
    try testing.expectEqual(@as(u32, 2), std.mem.readInt(u32, canvas_shot[16..20], .big));
}

const tone_wav =
    "data:audio/wav;base64,UklGRiYAAABXQVZFZm10IBAAAAABAAEAESsAACJWAAACABAAZGF0YQIAAAAA";

test "capture lists audio and exports data url file" {
    defer testing.test_session.closeAllPages();
    const page = try testing.test_session.createPage();
    try page.navigate(
        "data:text/html,<!doctype html><audio id=a src='" ++ tone_wav ++ "'></audio>",
        .{},
    );
    try testing.waitForFrame();
    const frame = page.frame().?;
    const json = try listMediaJson(testing.arena_allocator, frame);
    try testing.expect(std.mem.indexOf(u8, json, "\"kind\":\"audio\"") != null);
    const loaded = try mediaBytes(testing.arena_allocator, frame, "#a");
    try testing.expect(std.mem.startsWith(u8, loaded, "RIFF"));
    const file = try mediaFile(testing.arena_allocator, frame, "audio");
    try testing.expect(std.mem.startsWith(u8, file, "RIFF"));
}
