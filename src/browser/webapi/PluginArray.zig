// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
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
const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const fingerprint = @import("../fingerprint.zig");
const GenericIterator = @import("collections/iterator.zig").Entry;

pub fn registerTypes() []const type {
    return &.{ PluginArray, Plugin, MimeType, ValueIterator, MimeTypeArray, MimeValueIterator };
}

const PluginArray = @This();

// Keep this 1-byte so Navigator._plugins is not placed at offset 0.
_pad: bool = false,

const PluginDesc = struct {
    name: []const u8,
    filename: []const u8,
    description: []const u8,
};

const MimeDesc = struct {
    type_name: []const u8,
    description: []const u8,
    suffixes: []const u8,
};

const CHROME_PDF = [_]PluginDesc{
    .{ .name = "PDF Viewer", .filename = "internal-pdf-viewer", .description = "Portable Document Format" },
    .{ .name = "Chrome PDF Viewer", .filename = "internal-pdf-viewer", .description = "Portable Document Format" },
    .{ .name = "Chromium PDF Viewer", .filename = "internal-pdf-viewer", .description = "Portable Document Format" },
    .{ .name = "Microsoft Edge PDF Viewer", .filename = "internal-pdf-viewer", .description = "Portable Document Format" },
    .{ .name = "WebKit built-in PDF", .filename = "internal-pdf-viewer", .description = "Portable Document Format" },
};

const CHROME_MIME = [_]MimeDesc{
    .{ .type_name = "application/pdf", .description = "Portable Document Format", .suffixes = "pdf" },
    .{ .type_name = "text/pdf", .description = "Portable Document Format", .suffixes = "pdf" },
};

fn chromePdfEnabled() bool {
    return fingerprint.isChromeLike();
}

pub fn refresh(_: *const PluginArray) void {}

pub fn getLength(_: *const PluginArray) u32 {
    return if (chromePdfEnabled()) CHROME_PDF.len else 0;
}

pub fn getAtIndex(_: *const PluginArray, index: usize, frame: *Frame) ?*Plugin {
    if (!chromePdfEnabled() or index >= CHROME_PDF.len) return null;
    const nav = &frame.window._navigator;
    if (nav._plugin_items[index]) |plugin| return plugin;
    const plugin = frame._factory.create(Plugin{ ._index = @intCast(index) }) catch return null;
    nav._plugin_items[index] = plugin;
    return plugin;
}

fn isArrayIndexName(key: []const u8) bool {
    if (key.len == 0) return false;
    if (key.len > 1 and key[0] == '0') return false;
    for (key) |c| {
        if (c < '0' or c > '9') return false;
    }
    return true;
}

fn pluginByName(self: *const PluginArray, key: []const u8, frame: *Frame) ?*Plugin {
    if (!chromePdfEnabled()) return null;
    for (CHROME_PDF, 0..) |desc, i| {
        if (std.mem.eql(u8, desc.name, key)) return self.getAtIndex(i, frame);
    }
    return null;
}

pub fn getByName(self: *const PluginArray, key: []const u8, frame: *Frame) !?*Plugin {
    if (isArrayIndexName(key)) return error.NotHandled;
    return pluginByName(self, key, frame);
}

fn values(self: *PluginArray, frame: *Frame) !*ValueIterator {
    return .init(.{ .index = 0, .array = self }, frame);
}

const ValueIterator = GenericIterator(Iterator, null);

const Iterator = struct {
    index: u32 = 0,
    array: *PluginArray,

    pub fn next(self: *Iterator, frame: *Frame) ?*Plugin {
        const plugin = self.array.getAtIndex(self.index, frame) orelse return null;
        self.index += 1;
        return plugin;
    }
};

pub const Plugin = struct {
    _index: u8 = 0,
    // Each plugin owns its own MimeType objects. Sharing one pair across
    // plugins makes plugins[0][0] === plugins[1][0], which Chrome never does.
    _mimes: [2]?*MimeType = .{ null, null },

    pub fn getName(self: *const Plugin) []const u8 {
        return CHROME_PDF[self._index].name;
    }

    pub fn getFilename(self: *const Plugin) []const u8 {
        return CHROME_PDF[self._index].filename;
    }

    pub fn getDescription(self: *const Plugin) []const u8 {
        return CHROME_PDF[self._index].description;
    }

    pub fn getLength(_: *const Plugin) u32 {
        return CHROME_MIME.len;
    }

    pub fn getAtIndex(self: *Plugin, index: usize, frame: *Frame) ?*MimeType {
        if (!chromePdfEnabled() or index >= CHROME_MIME.len) return null;
        if (self._mimes[index]) |mime| return mime;
        const mime = frame._factory.create(MimeType{
            ._index = @intCast(index),
            ._plugin = self._index,
        }) catch return null;
        self._mimes[index] = mime;
        return mime;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Plugin);
        pub const Meta = struct {
            pub const name = "Plugin";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const name = bridge.accessor(Plugin.getName, null, .{});
        pub const filename = bridge.accessor(Plugin.getFilename, null, .{});
        pub const description = bridge.accessor(Plugin.getDescription, null, .{});
        pub const length = bridge.accessor(Plugin.getLength, null, .{});
        pub const @"[int]" = bridge.indexedReadWrite(Plugin.getAtIndex, null, null, queryPluginMimeIndex, pluginMimeIndexes, .{ .null_as_undefined = true });
        pub const @"[str]" = bridge.namedIndexed(_namedGet, null, null, pluginMimeNames, queryPluginMimeName, .{ .null_as_undefined = true });
        pub const item = bridge.function(_item, .{});
        fn _item(self: *Plugin, index: i32, frame: *Frame) ?*MimeType {
            if (index < 0) return null;
            return self.getAtIndex(@intCast(index), frame);
        }
        pub const namedItem = bridge.function(_namedItem, .{});
        fn _namedItem(self: *Plugin, key: []const u8, frame: *Frame) ?*MimeType {
            return pluginMimeByName(self, key, frame);
        }
        fn _namedGet(self: *Plugin, key: []const u8, frame: *Frame) !?*MimeType {
            if (isArrayIndexName(key)) return error.NotHandled;
            return pluginMimeByName(self, key, frame);
        }
        // Chrome's Plugin is iterable: `for (const mime of navigator.plugins[0])`.
        pub const symbol_iterator = bridge.iterator(pluginValues, .{});
    };
};

pub const MimeType = struct {
    _index: u8 = 0,
    _plugin: u8 = 0,

    pub fn getType(self: *const MimeType) []const u8 {
        return CHROME_MIME[self._index].type_name;
    }

    pub fn getDescription(self: *const MimeType) []const u8 {
        return CHROME_MIME[self._index].description;
    }

    pub fn getSuffixes(self: *const MimeType) []const u8 {
        return CHROME_MIME[self._index].suffixes;
    }

    pub fn getEnabledPlugin(self: *const MimeType, frame: *Frame) ?*Plugin {
        return frame.window._navigator._plugins.getAtIndex(self._plugin, frame);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MimeType);
        pub const Meta = struct {
            pub const name = "MimeType";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const @"type" = bridge.accessor(MimeType.getType, null, .{});
        pub const description = bridge.accessor(MimeType.getDescription, null, .{});
        pub const suffixes = bridge.accessor(MimeType.getSuffixes, null, .{});
        pub const enabledPlugin = bridge.accessor(MimeType.getEnabledPlugin, null, .{});
    };
};

fn pluginMimeByName(plugin: *Plugin, key: []const u8, frame: *Frame) ?*MimeType {
    if (!chromePdfEnabled()) return null;
    for (CHROME_MIME, 0..) |desc, i| {
        if (std.mem.eql(u8, desc.type_name, key)) return plugin.getAtIndex(i, frame);
    }
    return null;
}

fn mimeAt(index: usize, frame: *Frame) ?*MimeType {
    // Chrome's mimeTypes entries are the first PDF plugin's MimeType objects.
    const plugin = frame.window._navigator._plugins.getAtIndex(0, frame) orelse return null;
    return plugin.getAtIndex(index, frame);
}

fn mimeKeyIndexes(frame: *Frame) !js.Array {
    const len: u32 = if (chromePdfEnabled()) CHROME_MIME.len else 0;
    var arr = frame.js.local.?.newArray(len);
    for (0..len) |i| {
        _ = try arr.set(@intCast(i), i, .{});
    }
    return arr;
}

fn mimeKeyNames(frame: *Frame) !js.Array {
    const len: u32 = if (chromePdfEnabled()) CHROME_MIME.len else 0;
    var arr = frame.js.local.?.newArray(len);
    for (0..len) |i| {
        _ = try arr.set(@intCast(i), CHROME_MIME[i].type_name, .{});
    }
    return arr;
}

fn pluginMimeIndexes(_: *const Plugin, frame: *Frame) !js.Array {
    return mimeKeyIndexes(frame);
}

fn pluginMimeNames(_: *const Plugin, frame: *Frame) !js.Array {
    return mimeKeyNames(frame);
}

fn mimeTypeIndexes(_: *const MimeTypeArray, frame: *Frame) !js.Array {
    return mimeKeyIndexes(frame);
}

fn mimeTypeNames(_: *const MimeTypeArray, frame: *Frame) !js.Array {
    return mimeKeyNames(frame);
}

fn pluginIndexes(_: *const PluginArray, frame: *Frame) !js.Array {
    const len: u32 = if (chromePdfEnabled()) CHROME_PDF.len else 0;
    var arr = frame.js.local.?.newArray(len);
    for (0..len) |i| {
        _ = try arr.set(@intCast(i), i, .{});
    }
    return arr;
}

fn pluginNames(_: *const PluginArray, frame: *Frame) !js.Array {
    const len: u32 = if (chromePdfEnabled()) CHROME_PDF.len else 0;
    var arr = frame.js.local.?.newArray(len);
    for (0..len) |i| {
        _ = try arr.set(@intCast(i), CHROME_PDF[i].name, .{});
    }
    return arr;
}

fn mimeTypeExists(key: []const u8) bool {
    if (!chromePdfEnabled()) return false;
    for (CHROME_MIME) |desc| {
        if (std.mem.eql(u8, desc.type_name, key)) return true;
    }
    return false;
}

fn queryPluginMimeIndex(_: *const Plugin, idx: u32) bool {
    return chromePdfEnabled() and idx < CHROME_MIME.len;
}

fn queryPluginMimeName(_: *const Plugin, key: []const u8) bool {
    return mimeTypeExists(key);
}

fn queryMimeTypeIndex(_: *const MimeTypeArray, idx: u32) bool {
    return chromePdfEnabled() and idx < CHROME_MIME.len;
}

fn queryMimeTypeName(_: *const MimeTypeArray, key: []const u8) bool {
    return mimeTypeExists(key);
}

fn queryPluginIndex(_: *const PluginArray, idx: u32) bool {
    return chromePdfEnabled() and idx < CHROME_PDF.len;
}

fn queryPluginName(_: *const PluginArray, key: []const u8) bool {
    if (!chromePdfEnabled()) return false;
    for (CHROME_PDF) |desc| {
        if (std.mem.eql(u8, desc.name, key)) return true;
    }
    return false;
}

const MimeIterator = struct {
    index: u32 = 0,

    pub fn next(self: *MimeIterator, frame: *Frame) ?*MimeType {
        const mime = mimeAt(self.index, frame) orelse return null;
        self.index += 1;
        return mime;
    }
};

const MimeValueIterator = GenericIterator(MimeIterator, null);

fn mimeValues(_: *MimeTypeArray, frame: *Frame) !*MimeValueIterator {
    return .init(.{ .index = 0 }, frame);
}

fn pluginValues(_: *Plugin, frame: *Frame) !*MimeValueIterator {
    return .init(.{ .index = 0 }, frame);
}

fn mimeByName(key: []const u8, frame: *Frame) ?*MimeType {
    for (CHROME_MIME, 0..) |desc, i| {
        if (std.mem.eql(u8, desc.type_name, key)) return mimeAt(i, frame);
    }
    return null;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(PluginArray);

    pub const Meta = struct {
        pub const name = "PluginArray";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
        pub const empty_with_no_proto = true;
    };

    pub const length = bridge.accessor(PluginArray.getLength, null, .{});
    pub const refresh = bridge.function(PluginArray.refresh, .{});
    pub const @"[int]" = bridge.indexedReadWrite(PluginArray.getAtIndex, null, null, queryPluginIndex, pluginIndexes, .{ .null_as_undefined = true });
    pub const @"[str]" = bridge.namedIndexed(PluginArray.getByName, null, null, pluginNames, queryPluginName, .{ .null_as_undefined = true });
    pub const item = bridge.function(_item, .{});
    fn _item(self: *const PluginArray, index: i32, frame: *Frame) ?*Plugin {
        if (index < 0) return null;
        return self.getAtIndex(@intCast(index), frame);
    }
    pub const namedItem = bridge.function(PluginArray.pluginByName, .{});
    pub const symbol_iterator = bridge.iterator(PluginArray.values, .{});
};

pub const MimeTypeArray = struct {
    _pad: bool = false,

    pub fn getLength(_: *const MimeTypeArray) u32 {
        return if (chromePdfEnabled()) CHROME_MIME.len else 0;
    }

    pub fn getAtIndex(_: *const MimeTypeArray, index: usize, frame: *Frame) ?*MimeType {
        return mimeAt(index, frame);
    }

    pub fn getByName(_: *const MimeTypeArray, key: []const u8, frame: *Frame) !?*MimeType {
        if (isArrayIndexName(key)) return error.NotHandled;
        return mimeByName(key, frame);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MimeTypeArray);

        pub const Meta = struct {
            pub const name = "MimeTypeArray";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };

        pub const length = bridge.accessor(MimeTypeArray.getLength, null, .{});
        pub const item = bridge.function(_item, .{});
        fn _item(self: *const MimeTypeArray, index: i32, frame: *Frame) ?*MimeType {
            if (index < 0) return null;
            return self.getAtIndex(@intCast(index), frame);
        }
        pub const namedItem = bridge.function(_namedItem, .{});
        fn _namedItem(_: *const MimeTypeArray, key: []const u8, frame: *Frame) ?*MimeType {
            return mimeByName(key, frame);
        }
        pub const @"[int]" = bridge.indexedReadWrite(MimeTypeArray.getAtIndex, null, null, queryMimeTypeIndex, mimeTypeIndexes, .{ .null_as_undefined = true });
        pub const @"[str]" = bridge.namedIndexed(MimeTypeArray.getByName, null, null, mimeTypeNames, queryMimeTypeName, .{ .null_as_undefined = true });
        pub const symbol_iterator = bridge.iterator(mimeValues, .{});
    };
};
