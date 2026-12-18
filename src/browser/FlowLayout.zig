//! Cached CSS formatting contexts. Only numeric boxes survive a layout pass.
const std = @import("std");
const Frame = @import("Frame.zig");
const StyleManager = @import("StyleManager.zig");
const Element = @import("webapi/Element.zig");
const Text = @import("webapi/cdata/Text.zig");
const CSS = @import("webapi/CSS.zig");
const measure = @import("text_measure.zig");
const TextMetrics = @import("webapi/canvas/TextMetrics.zig");
const FlowLayout = @This();
const Allocator = std.mem.Allocator;

const Property = extern struct {
    name: [*]const u8,
    name_len: usize,
    value: [*]const u8,
    value_len: usize,
};

const Input = extern struct {
    parent: usize,
    display: u32,
    properties: [*]const Property,
    properties_len: usize,
    words: [*]const f32,
    words_len: usize,
    space: f32,
    line_height: f32,
    natural_width: f32,
    natural_height: f32,
};
const Box = extern struct { x: f32, y: f32, width: f32, height: f32 };
extern "c" fn lp_flow_layout(input: [*]const Input, count: usize, width: f32, height: f32, out: [*]Box) bool;

pub const Entry = struct { root: *Element, box: Box };
version: ?usize = null,
boxes: std.AutoHashMapUnmanaged(*Element, Entry) = .empty,
busy: bool = false,

pub fn invalidate(self: *FlowLayout) void {
    self.version = null;
}

pub fn get(self: *FlowLayout, el: *Element, frame: *Frame) ?Entry {
    if (self.busy or !el.asNode().isConnected()) return null;
    if (self.version != frame._page.dom_version) {
        self.boxes.clearRetainingCapacity();
        self.version = frame._page.dom_version;
    }
    if (self.boxes.get(el)) |entry| return entry;
    self.busy = true;
    defer self.busy = false;

    const sm = &frame._style_manager;
    var root: ?*Element = null;
    var parent: ?*Element = el;
    var hops: usize = 0;
    while (parent) |candidate| : (parent = candidate.asNode().parentElement()) {
        hops += 1;
        if (hops > 128) return null;
        const display = sm.display(candidate, .materialize);
        if (display == .none) return null;
        if (display == .flex or display == .grid) root = candidate;
        if (sm.layoutBox(candidate).position) |position| {
            if (std.ascii.eqlIgnoreCase(position, "fixed")) break;
        }
    }
    // Standalone text boxes need wrapping even outside flex/grid containers.
    if (root == null and sm.layoutBox(el).width != null and el.asNode().firstChild() != null) {
        if (el.asNode().firstChild().?.is(Text) != null and el.asNode().firstChild().?.nextSibling() == null) root = el;
    }
    const container = root orelse return null;
    if (self.boxes.contains(container)) return null;
    self.compute(container, frame) catch return null;
    return self.boxes.get(el);
}

fn compute(self: *FlowLayout, root: *Element, frame: *Frame) !void {
    const scratch = try frame.getArena(.medium, "FlowLayout");
    defer scratch.release();
    const alloc = scratch.allocator();
    var builder = Builder{ .alloc = alloc, .frame = frame };
    try builder.add(root, 0, 0);
    const viewport = frame.frameViewport();
    const w = root.containingBlockSize(frame, .width, 0) orelse @as(f64, @floatFromInt(viewport.width));
    const h = root.containingBlockSize(frame, .height, 0) orelse @as(f64, @floatFromInt(viewport.height));
    const out = try alloc.alloc(Box, builder.nodes.items.len);
    if (!lp_flow_layout(builder.nodes.items.ptr, out.len, @floatCast(w), @floatCast(h), out.ptr)) return error.LayoutFailed;
    try self.boxes.ensureUnusedCapacity(frame.arena, @intCast(out.len));
    for (builder.elements.items, out) |el, box| {
        self.boxes.putAssumeCapacity(el, .{ .box = box, .root = root });
    }
}

const Builder = struct {
    alloc: Allocator,
    frame: *Frame,
    nodes: std.ArrayList(Input) = .empty,
    elements: std.ArrayList(*Element) = .empty,
    word_count: usize = 0,

    fn add(self: *Builder, el: *Element, parent: usize, depth: usize) !void {
        if (depth > 64 or self.nodes.items.len >= 8192) return error.LayoutLimit;
        const frame = self.frame;
        const sm = &frame._style_manager;
        const display = sm.display(el, .materialize);
        const values = sm.flowValues(el);
        const edges = sm.edgesFor(el, &values);
        const font = sm.computedFontSize(el);
        const family = el.inlineFamily(frame);
        var props: std.ArrayList(Property) = .empty;
        var preserve = false;
        for (StyleManager.flow_names, values.values) |name, maybe| {
            var value = maybe orelse continue;
            if (value.len == 0 or value.len > 4096) continue;
            // Computed paint/font values are not layout inputs. The font
            // has already been resolved for the text measurement below.
            if (std.mem.eql(u8, name, "display") or std.mem.startsWith(u8, name, "font-") or
                std.mem.eql(u8, name, "color") or std.mem.eql(u8, name, "background-color") or
                std.mem.eql(u8, name, "opacity") or std.mem.eql(u8, name, "visibility")) continue;
            // Border widths are emitted once below, after style and shorthand resolution.
            if (std.mem.startsWith(u8, name, "border")) continue;
            if (std.mem.eql(u8, name, "white-space")) preserve = std.mem.startsWith(u8, value, "pre");
            if (std.mem.endsWith(u8, value, "vw") or std.mem.endsWith(u8, value, "vh")) {
                if (CSS.parseDimensionViewport(value, frame)) |n| value = try std.fmt.allocPrint(self.alloc, "{d}px", .{n});
            } else if (std.mem.endsWith(u8, value, "em")) {
                if (el.fontRelativeLength(value, frame)) |n| value = try std.fmt.allocPrint(self.alloc, "{d}px", .{n});
            }
            try props.append(self.alloc, .{ .name = name.ptr, .name_len = name.len, .value = value.ptr, .value_len = value.len });
        }
        inline for (StyleManager.sides, 0..) |side, i| {
            if (edges.border[i] > 0) {
                const key = "border-" ++ side ++ "-width";
                const value = try std.fmt.allocPrint(self.alloc, "{d}px", .{edges.border[i]});
                try props.append(self.alloc, .{ .name = key.ptr, .name_len = key.len, .value = value.ptr, .value_len = value.len });
            }
        }
        var words: std.ArrayList(f32) = .empty;
        var child = el.asNode().firstChild();
        while (child) |node| : (child = node.nextSibling()) {
            const t = node.is(Text) orelse continue;
            const raw = t.asCData().getData().str();
            var parts = std.mem.splitScalar(u8, raw, '\n');
            var first = true;
            while (parts.next()) |part| {
                if (!first and preserve) try words.append(self.alloc, -1);
                first = false;
                var tokens = std.mem.tokenizeAny(u8, part, &std.ascii.whitespace);
                while (tokens.next()) |token| {
                    self.word_count += 1;
                    if (self.word_count > 65536) return error.LayoutLimit;
                    try words.append(self.alloc, @floatCast(TextMetrics.advance(token, font) orelse measure.widthForFamily(token, font, family)));
                }
            }
        }
        const replaced = switch (el.getTag()) {
            .img, .iframe, .input, .textarea, .button, .select, .canvas => true,
            else => false,
        };
        const i = self.nodes.items.len;
        try self.elements.append(self.alloc, el);
        try self.nodes.append(self.alloc, .{
            .parent = parent,
            .display = if (display == .flex) 1 else if (display == .grid) 2 else 0,
            .properties = props.items.ptr,
            .properties_len = props.items.len,
            .words = words.items.ptr,
            .words_len = words.items.len,
            .space = @floatCast(TextMetrics.advance(" ", font) orelse measure.widthForFamily(" ", font, family)),
            .line_height = @floatCast(font * 1.2),
            .natural_width = if (replaced) @floatCast(el.getElementAxis(frame, .width).value) else 0,
            .natural_height = if (replaced) @floatCast(el.getElementAxis(frame, .height).value) else 0,
        });
        if (replaced) return;
        child = el.asNode().firstChild();
        while (child) |node| : (child = node.nextSibling()) {
            const item = node.is(Element) orelse continue;
            if (sm.hasDisplayNone(item, .materialize)) continue;
            if (sm.layoutBox(item).position) |pos| {
                if (std.ascii.eqlIgnoreCase(pos, "fixed")) continue;
            }
            try self.add(item, i, depth + 1);
        }
    }
};
