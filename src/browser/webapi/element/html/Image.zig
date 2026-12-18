const lp = @import("lightpanda");
const std = @import("std");
const js = @import("../../../js/js.zig");
const Factory = @import("../../../Factory.zig");
const Frame = @import("../../../Frame.zig");
const Node = @import("../../Node.zig");
const Element = @import("../../Element.zig");
const HtmlElement = @import("../Html.zig");
const image_size = @import("../../../image_size.zig");
const image_pixels = @import("../../../image_pixels.zig");

const log = lp.log;
const String = lp.String;

const Image = @This();

pub const Proto = HtmlElement;

_generation: u32 = 0,
// Per spec, false only while a fetch is in flight.
_complete: bool = true,
_natural_w: u32 = 0,
_natural_h: u32 = 0,
// First HTTP (or data:) body. Page-arena; not decoded until asked.
_bytes: ?[]const u8 = null,
_mime: []const u8 = "",
_rgba: ?[]const u8 = null,
_rgba_w: u32 = 0,
_rgba_h: u32 = 0,
// Chrome paints a 16×16 broken-image icon; sannysoft / intoli read width/height.
_broken: bool = false,

_proto_canary: if (lp.IS_DEBUG) *HtmlElement else void = undefined,

pub fn constructor(w_: ?u32, h_: ?u32, frame: *Frame) !*Image {
    const node = try Frame.node_factory.createElementNS(frame, .html, "img", null);
    const el = node.as(Element);

    if (w_) |w| blk: {
        const w_string = std.fmt.bufPrint(&frame.buf, "{d}", .{w}) catch break :blk;
        try el.setAttributeSafe(comptime .wrap("width"), .wrap(w_string), frame);
    }
    if (h_) |h| blk: {
        const h_string = std.fmt.bufPrint(&frame.buf, "{d}", .{h}) catch break :blk;
        try el.setAttributeSafe(comptime .wrap("height"), .wrap(h_string), frame);
    }
    return el.as(Image);
}

pub fn asElement(self: *Image) *Element {
    return Factory.protoOf(self).asElement();
}
pub fn asConstElement(self: *const Image) *const Element {
    return Factory.protoOf(self).asElement();
}
pub fn asNode(self: *Image) *Node {
    return self.asElement().asNode();
}

pub fn getSrc(self: *const Image, frame: *Frame) ![]const u8 {
    const element = self.asConstElement();
    const src = element.getAttributeSafe(comptime .wrap("src")) orelse return "";
    if (src.len == 0) {
        return "";
    }
    return element.asConstNode().resolveURLReflect(src, frame, .{});
}

pub fn setSrc(self: *Image, value: []const u8, frame: *Frame) !void {
    return self.asElement().setAttributeSafe(comptime .wrap("src"), .wrap(value), frame);
}

pub fn getLoading(self: *const Image) []const u8 {
    return self.asConstElement().getAttributeSafe(comptime .wrap("loading")) orelse "eager";
}

pub fn setLoading(self: *Image, value: []const u8, frame: *Frame) !void {
    try self.asElement().setAttributeSafe(comptime .wrap("loading"), .wrap(value), frame);
}

pub fn getNaturalWidth(self: *const Image) u32 {
    return self._natural_w;
}

pub fn getNaturalHeight(self: *const Image) u32 {
    return self._natural_h;
}

fn attrU32(self: *const Image, comptime name: []const u8) ?u32 {
    const attr = self.asConstElement().getAttributeSafe(comptime .wrap(name)) orelse return null;
    return std.fmt.parseUnsigned(u32, attr, 10) catch 0;
}

pub fn getWidth(self: *const Image) u32 {
    return attrU32(self, "width") orelse if (self._broken) 16 else self._natural_w;
}

pub fn getHeight(self: *const Image) u32 {
    return attrU32(self, "height") orelse if (self._broken) 16 else self._natural_h;
}

pub fn markBroken(self: *Image) void {
    self._broken = true;
    self._natural_w = 0;
    self._natural_h = 0;
    self._bytes = null;
    self._mime = "";
    self._rgba = null;
}

// Both the fetch buffer and cache entry live in the owning Page's arena.
pub fn setPageBytes(self: *Image, frame: *Frame, bytes: []const u8, mime: []const u8) void {
    const arena = frame._page.frame_arena;
    self._complete = true;
    self._bytes = bytes;
    self._mime = arena.dupe(u8, if (mime.len == 0) image_size.sniffMime(bytes) else mime) catch "";
    self._rgba = null;
    if (image_size.probe(bytes)) |dim| {
        self._natural_w = dim.width;
        self._natural_h = dim.height;
    }
    @import("../../../sdk_trace.zig").tapImage("img", self.getSrc(frame) catch "", self._mime, self._natural_w, self._natural_h, self._bytes orelse bytes);
}

pub fn decodedRgba(self: *Image, frame: *Frame) ?image_pixels.View {
    if (self._rgba) |px| {
        return .{ .rgba = px, .width = self._rgba_w, .height = self._rgba_h };
    }
    const bytes = self._bytes orelse return null;
    const decoded = image_pixels.decode(bytes) orelse return null;
    defer decoded.deinit();
    const copy = frame._page.frame_arena.dupe(u8, decoded.rgba) catch return null;
    self._rgba = copy;
    self._rgba_w = decoded.width;
    self._rgba_h = decoded.height;
    if (self._natural_w == 0) self._natural_w = decoded.width;
    if (self._natural_h == 0) self._natural_h = decoded.height;
    return .{ .rgba = copy, .width = decoded.width, .height = decoded.height };
}

pub fn setWidth(self: *Image, value: u32, frame: *Frame) !void {
    const text = std.fmt.bufPrint(&frame.buf, "{d}", .{value}) catch return;
    try self.asElement().setAttributeSafe(comptime .wrap("width"), .wrap(text), frame);
}

pub fn setHeight(self: *Image, value: u32, frame: *Frame) !void {
    const text = std.fmt.bufPrint(&frame.buf, "{d}", .{value}) catch return;
    try self.asElement().setAttributeSafe(comptime .wrap("height"), .wrap(text), frame);
}

pub fn getComplete(self: *const Image) bool {
    return self._complete;
}

/// Nothing is decoded here, so the image is always ready to insert.
pub fn decode(_: *const Image, frame: *Frame) !js.Promise {
    return frame.js.local.?.resolvePromise(js.Undefined{});
}

/// The one funnel for "this element's src became current": parser-created
/// images, `img.src = ...` and `setAttribute`/`removeAttribute("src")` all
/// land here.
pub fn imageAddedCallback(self: *Image, frame: *Frame) !void {
    // if we're planning on navigating to another frame, don't trigger a load event
    // or start fetching a resource.
    if (frame.isGoingAway()) {
        return;
    }

    for (frame._lazy_images.items, 0..) |waiting, i| {
        if (waiting == self) {
            _ = frame._lazy_images.swapRemove(i);
            break;
        }
    }
    self._generation +%= 1;
    self._complete = true;
    self._natural_w = 0;
    self._natural_h = 0;
    self._broken = false;
    self._bytes = null;
    self._mime = "";
    self._rgba = null;

    const element = self.asElement();
    // Exit if src not set.
    const src = element.getAttributeSafe(comptime .wrap("src")) orelse return;
    if (src.len == 0) return;

    if (std.mem.startsWith(u8, src, "data:")) {
        if (image_size.decodeDataUrl(frame._page.frame_arena, src)) |got| {
            self._bytes = got.bytes;
            self._mime = got.mime;
            if (image_size.probe(got.bytes)) |dim| {
                self._natural_w = dim.width;
                self._natural_h = dim.height;
            }
            @import("../../../sdk_trace.zig").tapImage("img", src, self._mime, self._natural_w, self._natural_h, got.bytes);
        } else if (image_size.fromDataUrl(src)) |dim| {
            self._natural_w = dim.width;
            self._natural_h = dim.height;
        }
        return frame.queueLoad(Factory.protoOf(self));
    }

    if (!frame._session.load_resources.image) {
        self.markBroken();
        return frame.queueElementEvent(Factory.protoOf(self), .@"error");
    }
    if (std.ascii.eqlIgnoreCase(self.getLoading(), "lazy") and
        !@import("../../IntersectionObserver.zig").inViewport(element, frame))
    {
        try frame._lazy_images.append(frame.arena, self);
        self._complete = false;
        return;
    }
    try self.startLoad(frame, src);
}

pub fn startLoad(self: *Image, frame: *Frame, src: []const u8) !void {
    Frame.resource_load.image(frame, self, src) catch |err| {
        log.warn(.http, "image fetch", .{ .err = err, .src = src });
        self.markBroken();
        return frame.queueElementEvent(Factory.protoOf(self), .@"error");
    };
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Image);

    pub const Meta = struct {
        pub const name = "HTMLImageElement";
        pub const constructor_alias = "Image";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const constructor = bridge.constructor(Image.constructor, .{});
    pub const src = bridge.accessor(Image.getSrc, Image.setSrc, .{ .ce_reactions = true });
    pub const currentSrc = bridge.accessor(Image.getSrc, null, .{});
    pub const alt = reflect.string("alt");
    pub const width = bridge.accessor(Image.getWidth, Image.setWidth, .{ .ce_reactions = true });
    pub const height = bridge.accessor(Image.getHeight, Image.setHeight, .{ .ce_reactions = true });
    pub const crossOrigin = reflect.enumerated("crossorigin", &.{ "anonymous", "use-credentials" }, .{ .missing = null, .nullable = true, .invalid = "anonymous" });
    pub const loading = bridge.accessor(Image.getLoading, Image.setLoading, .{ .ce_reactions = true });
    const reflect = Element.Reflect(Image);
    pub const srcset = reflect.string("srcset");
    pub const useMap = reflect.string("usemap");
    pub const isMap = reflect.boolean("ismap");
    pub const referrerPolicy = reflect.referrerPolicy();
    pub const decoding = reflect.enumerated("decoding", &.{ "async", "sync", "auto" }, .{ .missing = "auto" });
    // Obsolete
    pub const name = reflect.string("name");
    pub const lowsrc = reflect.url("lowsrc");
    pub const @"align" = reflect.string("align");
    pub const hspace = reflect.unsignedLong("hspace", .{});
    pub const vspace = reflect.unsignedLong("vspace", .{});
    pub const longDesc = reflect.url("longdesc");
    pub const border = reflect.stringNullToEmpty("border");

    pub const naturalWidth = bridge.accessor(Image.getNaturalWidth, null, .{});
    pub const naturalHeight = bridge.accessor(Image.getNaturalHeight, null, .{});
    pub const complete = bridge.accessor(Image.getComplete, null, .{});
    pub const decode = bridge.function(Image.decode, .{});
};

pub const Build = struct {
    pub fn created(node: *Node, frame: *Frame) !void {
        const self = node.as(Image);
        return self.imageAddedCallback(frame);
    }

    pub fn attributeChange(element: *Element, name: String, _: String, frame: *Frame) !void {
        if (!name.eql(comptime .wrap("src"))) {
            return;
        }
        return element.as(Image).imageAddedCallback(frame);
    }

    // Removing the src leaves no request to make, but any in-flight one still
    // has to be invalidated.
    pub fn attributeRemove(element: *Element, name: String, frame: *Frame) !void {
        if (!name.eql(comptime .wrap("src"))) {
            return;
        }
        return element.as(Image).imageAddedCallback(frame);
    }
};

const testing = @import("../../../../testing.zig");
test "WebApi: HTML.Image" {
    try testing.htmlRunner("element/html/image.html", .{});
}

test "WebApi: HTML.Image fetch" {
    try testing.htmlRunner("element/html/image_fetch.html", .{ .load_resources = .{ .image = true } });
}
