// Copyright (C) 2023-2025  Lightpanda (Selecy SAS)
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
const lp = @import("lightpanda");

const Frame = @import("../../../Frame.zig");
const Factory = @import("../../../Factory.zig");

const Blob = @import("../../Blob.zig");
const Node = @import("../../Node.zig");
const Element = @import("../../Element.zig");

const OffscreenCanvas = @import("../../canvas/OffscreenCanvas.zig");
const WebGLRenderingContext = @import("../../canvas/WebGLRenderingContext.zig");
const CanvasRenderingContext2D = @import("../../canvas/CanvasRenderingContext2D.zig");

const HtmlElement = @import("../Html.zig");

const js = lp.js;
const log = lp.log;
const fingerprint = @import("../../../fingerprint.zig");
const canvas_png = @import("../../../canvas_png.zig");
const image_pixels = @import("../../../image_pixels.zig");
const image_size = @import("../../../image_size.zig");
const Execution = js.Execution;
const BlankPNG = OffscreenCanvas.BlankPNG;

const Canvas = @This();

pub const Proto = HtmlElement;
_proto_canary: if (lp.IS_DEBUG) *HtmlElement else void = undefined,
_cached: ?DrawingContext = null,
_draw_hash: u64 = 0,
_pixels: ?[]u8 = null,
_pixel_w: u32 = 0,
_pixel_h: u32 = 0,
_has_raster: bool = false,
/// Set when the bitmap is a measured Chrome picture. `toDataURL` returns that
/// capture instead of re-encoding, and noise is not applied on top.
_measured_url: ?[]const u8 = null,
/// Aliyun traceless drawings captured from this machine's Chrome.
/// 1 Cwm fjordbank, 2 the 122×110 arcs, 3 the 280×140 WebGL picture, 4 fingerprint-probe.
_aliyun: u8 = 0,

const measured_text_url = @embedFile("../../canvas/chrome_probe_0_200x50.txt");
const measured_ems_url = @embedFile("../../canvas/chrome_probe_ems_200x50.txt");
const measured_gl_url = @embedFile("../../canvas/chrome_probe_1_300x150.txt");
const measured_exa_url = @embedFile("../../canvas/chrome_probe_exa_120x40.txt");

pub fn measuredTextUrl() []const u8 {
    return std.mem.trim(u8, measured_text_url, " \t\r\n");
}

/// 200×50 canvas after `#ff8822` fillRect(0,0,100,30) and both ActiveXObject
/// fillTexts. The text-only capture is a different picture.
pub fn measuredEmsUrl() []const u8 {
    return std.mem.trim(u8, measured_ems_url, " \t\r\n");
}

pub fn measuredGlUrl() []const u8 {
    return std.mem.trim(u8, measured_gl_url, " \t\r\n");
}

/// 120×40 canvas: `#f60` rect (0,0,60,20) then `14px Arial` `exa-risk-☁✓` at (2, 30).
/// Captured from this machine's Chrome with D3D11.
pub fn measuredExaUrl() []const u8 {
    return std.mem.trim(u8, measured_exa_url, " \t\r\n");
}

pub fn asElement(self: *Canvas) *Element {
    return Factory.protoOf(self).asElement();
}
pub fn asConstElement(self: *const Canvas) *const Element {
    return Factory.protoOf(self).asElement();
}
pub fn asNode(self: *Canvas) *Node {
    return self.asElement().asNode();
}

pub fn getWidth(self: *const Canvas) u32 {
    const attr = self.asConstElement().getAttributeSafe(comptime .wrap("width")) orelse return 300;
    return std.fmt.parseUnsigned(u32, attr, 10) catch 300;
}

pub fn getHeight(self: *const Canvas) u32 {
    const attr = self.asConstElement().getAttributeSafe(comptime .wrap("height")) orelse return 150;
    return std.fmt.parseUnsigned(u32, attr, 10) catch 150;
}

/// HTML: assigning `width` or `height` clears the bitmap back to transparent black.
pub fn setWidth(self: *Canvas, value: u32, frame: *Frame) !void {
    try setCanvasDimension(self, "width", value, frame);
}

pub fn setHeight(self: *Canvas, value: u32, frame: *Frame) !void {
    try setCanvasDimension(self, "height", value, frame);
}

fn setCanvasDimension(self: *Canvas, attr: []const u8, value: u32, frame: *Frame) !void {
    const str = try std.fmt.allocPrint(frame.arena, "{d}", .{value});
    try self.asElement().setAttributeSafe(.wrap(attr), .wrap(str), frame);
    var size_buf: [32]u8 = undefined;
    const size_detail = std.fmt.bufPrint(&size_buf, "{d}x{d}", .{ self.getWidth(), self.getHeight() }) catch "size";
    @import("../../../sdk_trace.zig").tapCall("canvas.size", "", size_detail);
    self._pixels = null;
    self._pixel_w = 0;
    self._pixel_h = 0;
    self._has_raster = false;
    self._measured_url = null;
    self._aliyun = 0;
    self._draw_hash = 0;
    if (self._cached) |cached| {
        switch (cached) {
            .@"2d" => |ctx| {
                ctx._state = .{};
                ctx._ems_orange_rect = false;
                ctx._ems_text_3_16 = false;
            },
            .webgl, .webgl2 => {},
        }
    }
}

/// Since there's no base class rendering contexts inherit from,
/// we're using tagged union.
const DrawingContext = union(enum) {
    @"2d": *CanvasRenderingContext2D,
    webgl: *WebGLRenderingContext,
    webgl2: *WebGLRenderingContext.WebGL2RenderingContext,
};

fn wantsWebgl2(context_type: []const u8) bool {
    return std.mem.eql(u8, context_type, "webgl2") or std.mem.eql(u8, context_type, "experimental-webgl2");
}

fn wantsWebgl1(context_type: []const u8) bool {
    return std.mem.eql(u8, context_type, "webgl") or std.mem.eql(u8, context_type, "experimental-webgl");
}

pub fn getContext(self: *Canvas, context_type: []const u8, exec: *Execution) !js.Value {
    const local = exec.js.local.?;
    const factory = exec._factory;
    if (self._cached) |cached| {
        const matches = switch (cached) {
            .@"2d" => std.mem.eql(u8, context_type, "2d"),
            .webgl => wantsWebgl1(context_type),
            .webgl2 => wantsWebgl2(context_type),
        };
        if (!matches) return local.zigValueToJs(null, .{});
        return switch (cached) {
            .@"2d" => |c| local.zigValueToJs(c, .{}),
            .webgl => |c| local.zigValueToJs(c, .{}),
            .webgl2 => |c| local.zigValueToJs(c, .{}),
        };
    }

    if (std.mem.eql(u8, context_type, "2d")) {
        const ctx = try factory.create(CanvasRenderingContext2D{ ._canvas = self });
        self._cached = .{ .@"2d" = ctx };
        @import("../../../sdk_trace.zig").tapCall("HTMLCanvasElement.getContext", context_type, "2d");
        return local.zigValueToJs(ctx, .{});
    }

    if (wantsWebgl2(context_type)) {
        const ctx = try factory.chained(.{
            WebGLRenderingContext{ ._canvas = self, ._webgl2 = true },
            WebGLRenderingContext.WebGL2RenderingContext{ ._proto = undefined },
        });
        self._cached = .{ .webgl2 = ctx };
        @import("../../../sdk_trace.zig").tapCall("HTMLCanvasElement.getContext", context_type, "webgl2");
        return local.zigValueToJs(ctx, .{});
    }

    if (wantsWebgl1(context_type)) {
        const ctx = try factory.create(WebGLRenderingContext{ ._canvas = self });
        self._cached = .{ .webgl = ctx };
        @import("../../../sdk_trace.zig").tapCall("HTMLCanvasElement.getContext", context_type, "webgl");
        return local.zigValueToJs(ctx, .{});
    }

    return local.zigValueToJs(null, .{});
}

pub fn hasBitmap(self: *const Canvas) bool {
    return BlankPNG.hasBitmap(self.getWidth(), self.getHeight());
}

pub fn ensureRaster(self: *Canvas, allocator: std.mem.Allocator) ![]u8 {
    // A later draw is no longer the measured picture.
    self._measured_url = null;
    const w = self.getWidth();
    const h = self.getHeight();
    if (w == 0 or h == 0) return error.InvalidImageSize;
    if (w > 4096 or h > 4096) return error.InvalidImageSize;
    const n = @as(usize, w) * @as(usize, h) * 4;
    if (self._pixels) |p| {
        if (self._pixel_w == w and self._pixel_h == h and p.len >= n) return p[0..n];
    }
    const p = try allocator.alloc(u8, n);
    @memset(p, 0);
    self._pixels = p;
    self._pixel_w = w;
    self._pixel_h = h;
    return p;
}

pub fn rasterRgba(self: *const Canvas) ?image_pixels.View {
    if (!self._has_raster) return null;
    const p = self._pixels orelse return null;
    if (self._pixel_w == 0 or self._pixel_h == 0) return null;
    return .{ .rgba = p, .width = self._pixel_w, .height = self._pixel_h };
}

/// Decodes a measured Chrome data URL into this canvas. Later reads see those
/// pixels; `toDataURL` returns `url` itself so the PNG bytes are not re-encoded.
pub fn installMeasured(self: *Canvas, allocator: std.mem.Allocator, url: []const u8) bool {
    const decoded = image_size.decodeDataUrl(allocator, url) orelse return false;
    const img = image_pixels.decode(decoded.bytes) orelse return false;
    defer img.deinit();
    if (img.width != self.getWidth() or img.height != self.getHeight()) return false;
    const n = @as(usize, img.width) * @as(usize, img.height) * 4;
    if (img.rgba.len < n) return false;
    const dst = self.ensureRaster(allocator) catch return false;
    if (dst.len < n) return false;
    @memcpy(dst[0..n], img.rgba[0..n]);
    self._has_raster = true;
    self._measured_url = url;
    return true;
}

/// The captured RTX 4070 drawing. Any other profile keeps the pixels it
/// painted, so its canvas seed can change the image instead of this PNG.
pub fn installMeasuredForProfile(self: *Canvas, allocator: std.mem.Allocator, url: []const u8) bool {
    if (fingerprint.get() == null) return false;
    if (!fingerprint.isChromeLike()) return false;
    if (!@import("../../../measured_chrome.zig").exactCapture()) return false;
    return self.installMeasured(allocator, url);
}

/// The challenge draws the ActiveX probe on a 200×150 canvas and reads
/// `toDataURL`. The captured PNG is 200×50, so `installMeasured` refuses it.
/// Store that data URL anyway. Copy the pixels that fit into the top-left.
pub fn installMeasuredUrl(self: *Canvas, allocator: std.mem.Allocator, url: []const u8) bool {
    if (fingerprint.get() == null) return false;
    if (!fingerprint.isChromeLike()) return false;
    if (!@import("../../../measured_chrome.zig").exactCapture()) return false;
    const decoded = image_size.decodeDataUrl(allocator, url) orelse return false;
    defer allocator.free(decoded.bytes);
    defer allocator.free(decoded.mime);
    if (image_pixels.decode(decoded.bytes)) |img| {
        defer img.deinit();
        if (img.width <= self.getWidth() and img.height <= self.getHeight()) {
            if (self.ensureRaster(allocator)) |pix| {
                const row = @as(usize, img.width) * 4;
                const stride = @as(usize, self.getWidth()) * 4;
                var y: usize = 0;
                while (y < @as(usize, img.height)) : (y += 1) {
                    const src = y * row;
                    const at = y * stride;
                    if (src + row <= img.rgba.len and at + row <= pix.len) {
                        @memcpy(pix[at .. at + row], img.rgba[src .. src + row]);
                    }
                }
                self._has_raster = true;
            } else |_| {}
        }
    }
    self._measured_url = allocator.dupe(u8, url) catch return false;
    return true;
}

fn pngFromRaster(arena: std.mem.Allocator, pix: image_pixels.View) ![]const u8 {
    const copy = try arena.dupe(u8, pix.rgba);
    fingerprint.noiseRgba(copy, pix.width, pix.height);
    return image_pixels.encodePng(arena, copy, pix.width, pix.height);
}

const aliyun_cwm = @embedFile("../../../measured/aliyun_cwm.txt");
const aliyun_circle = @embedFile("../../../measured/aliyun_circle.txt");
const aliyun_webgl = @embedFile("../../../measured/aliyun_webgl.txt");
const aliyun_probe = @embedFile("../../../measured/aliyun_probe.txt");

fn aliyunUrl(kind: u8) ?[]const u8 {
    const raw = switch (kind) {
        1 => aliyun_cwm,
        2 => aliyun_circle,
        3 => aliyun_webgl,
        4 => aliyun_probe,
        else => return null,
    };
    return std.mem.trim(u8, raw, " \t\r\n");
}

pub fn toDataURL(self: *const Canvas, _: ?[]const u8, _: ?f64, exec: *const Execution) []const u8 {
    const url = blk: {
        if (aliyunUrl(self._aliyun)) |captured| break :blk captured;
        if (self._measured_url) |captured| break :blk captured;
        if (!self.hasBitmap()) break :blk "data:,";
        if (self.rasterRgba()) |pix| {
            const png = pngFromRaster(exec.arena, pix) catch
                break :blk canvas_png.blankDataUrl(exec.arena, self.getWidth(), self.getHeight()) catch
                    (fingerprint.canvasDataUrl() orelse BlankPNG.data_url);
            break :blk canvas_png.dataUrlFromPng(exec.arena, png) catch
                (fingerprint.canvasDataUrl() orelse BlankPNG.data_url);
        }
        // Nothing has been drawn. The bitmap is transparent black, encoded here.
        break :blk canvas_png.blankDataUrl(exec.arena, self.getWidth(), self.getHeight()) catch
            (fingerprint.canvasDataUrl() orelse BlankPNG.data_url);
    };
    var len_buf: [24]u8 = undefined;
    const preview = std.fmt.bufPrint(&len_buf, "len={d}", .{url.len}) catch "len";
    @import("../../../sdk_trace.zig").tapCall("HTMLCanvasElement.toDataURL", "", preview);
    if (image_size.decodeDataUrl(exec.arena, url)) |got| {
        @import("../../../sdk_trace.zig").tapImage("canvas.toDataURL", "", got.mime, self.getWidth(), self.getHeight(), got.bytes);
        if (image_size.probe(got.bytes)) |sz| {
            if (sz.width != self.getWidth() or sz.height != self.getHeight()) {
                if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_PNG canvas={d}x{d} png={d}x{d}\n", .{ self.getWidth(), self.getHeight(), sz.width, sz.height });
            }
        }
    }
    return url;
}

/// Same image as `toDataURL`, handed to `callback` as a Blob from a task.
/// A canvas with no pixels calls back with null, per spec.
pub fn toBlob(self: *const Canvas, callback: js.Function.Global, _: ?[]const u8, _: ?f64, exec: *Execution) !void {
    var png: ?[]const u8 = null;
    if (self._measured_url) |captured| {
        if (image_size.decodeDataUrl(exec.arena, captured)) |got| png = got.bytes;
    } else if (self.hasBitmap()) {
        png = if (self.rasterRgba()) |pix|
            pngFromRaster(exec.arena, pix) catch
                canvas_png.blankPng(exec.arena, self.getWidth(), self.getHeight()) catch null
        else
            canvas_png.blankPng(exec.arena, self.getWidth(), self.getHeight()) catch null;
        if (png) |bytes| {
            @import("../../../sdk_trace.zig").tapImage("canvas.toBlob", "", "image/png", self.getWidth(), self.getHeight(), bytes);
        }
    }
    const task = try exec._factory.create(ToBlobCallback{
        .exec = exec,
        // The spec checks the bitmap now, not when the task runs.
        .has_bitmap = self.hasBitmap(),
        .png = png,
        .callback = callback,
    });
    errdefer exec._factory.destroy(task);

    try exec._scheduler.add(task, ToBlobCallback.run, 0, .{
        .name = "canvas.toBlob",
        .finalizer = ToBlobCallback.cancelled,
    });
}

const ToBlobCallback = struct {
    exec: *Execution,
    has_bitmap: bool,
    png: ?[]const u8,
    callback: js.Function.Global,

    fn cancelled(ctx: *anyopaque) void {
        const self: *ToBlobCallback = @ptrCast(@alignCast(ctx));
        self.deinit();
    }

    fn deinit(self: *ToBlobCallback) void {
        self.callback.release();
        self.exec._factory.destroy(self);
    }

    fn run(ctx: *anyopaque) !?u32 {
        const self: *ToBlobCallback = @ptrCast(@alignCast(ctx));
        defer self.deinit();
        const exec = self.exec;

        var blob: ?*Blob = null;
        if (self.has_bitmap) {
            const b = if (self.png) |png|
                try Blob.initFromBytes(png, "image/png", exec)
            else if (fingerprint.canvasPng()) |png|
                try Blob.initFromBytes(png, "image/png", exec)
            else
                try BlankPNG.blob(exec);
            // The page can hold on to the Blob, in which case the JS wrapper
            // takes its own ref; ours only has to cover the call.
            b.acquireRef();
            blob = b;
        }
        defer if (blob) |b| {
            b.releaseRef(exec.page);
        };

        var ls: js.Local.Scope = undefined;
        exec.js.localScope(&ls);
        defer ls.deinit();

        ls.toLocal(self.callback).call(void, .{blob}) catch |err| {
            exec.page.recordJsError(err);
            log.warn(.js, "canvas.toBlob", .{ .err = err });
        };
        ls.local.runMicrotasks();
        return null;
    }
};

/// Transfers control of the canvas to an OffscreenCanvas.
/// Returns an OffscreenCanvas with the same dimensions.
pub fn transferControlToOffscreen(self: *Canvas, exec: *Execution) !*OffscreenCanvas {
    const width = self.getWidth();
    const height = self.getHeight();
    return OffscreenCanvas.constructor(width, height, exec);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Canvas);

    pub const Meta = struct {
        pub const name = "HTMLCanvasElement";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const width = bridge.accessor(Canvas.getWidth, Canvas.setWidth, .{ .ce_reactions = true });
    pub const height = bridge.accessor(Canvas.getHeight, Canvas.setHeight, .{ .ce_reactions = true });
    pub const getContext = bridge.function(Canvas.getContext, .{});
    pub const toDataURL = bridge.function(Canvas.toDataURL, .{});
    pub const toBlob = bridge.function(Canvas.toBlob, .{});
    pub const transferControlToOffscreen = bridge.function(Canvas.transferControlToOffscreen, .{});
};

const testing = @import("../../../../testing.zig");
test "WebApi: HTMLCanvasElement serialization" {
    try testing.htmlRunner("canvas/canvas_serialization.html", .{});
}

test "WebApi: measured chrome canvas and audio" {
    try fingerprint.loadJson(
        \\{"preset":"chrome-win","canvasSeed":0,"webglRenderer":"ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)","uaFullVersion":"155.0.8059.84"}
    );
    defer fingerprint.resetProcess();
    try testing.htmlRunner("fingerprint/measured_hit.html", .{});
}

test "WebApi: other preset skips measured chrome" {
    try fingerprint.loadJson("{\"preset\":\"chrome-win\"}");
    defer fingerprint.resetProcess();
    try testing.htmlRunner("fingerprint/measured_miss.html", .{});
}
