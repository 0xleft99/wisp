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
const js = @import("../js/js.zig");

const Page = @import("../Page.zig");
const URL = @import("URL.zig");
const U = @import("../URL.zig");
const Frame = @import("../Frame.zig");
const DOMStringList = @import("collections/DOMStringList.zig");

const Location = @This();

_url: *URL,
_frame: *Frame,
_ancestors: ?*DOMStringList = null,
_rc: lp.RC = .{},

pub fn init(raw_url: []const u8, frame: *Frame) !*Location {
    const url = try URL.init(raw_url, null, &frame.js.execution);
    url.acquireRef();
    errdefer url.releaseRef(frame._page);

    return frame._factory.create(Location{
        ._url = url,
        ._frame = frame,
    });
}

pub fn deinit(self: *const Location, page: *Page) void {
    self._url.releaseRef(page);
    if (self._ancestors) |list| list.deinit(page);
}

/// Top window: empty. An iframe lists parent origins, nearest first.
/// Ruishu reads this off `contentWindow.location`.
pub fn getAncestorOrigins(self: *Location) !*DOMStringList {
    if (self._ancestors) |list| return list;
    const frame = self._frame;
    var buf: [8][]const u8 = undefined;
    var n: usize = 0;
    var parent = frame.parent;
    while (parent) |p| {
        if (n == buf.len) break;
        buf[n] = p.origin orelse "null";
        n += 1;
        parent = p.parent;
    }
    const arena = try frame._session.getArena(.small, "ancestorOrigins");
    errdefer arena.release();
    const items = try arena.dupe([]const u8, buf[0..n]);
    const list = try arena.create(DOMStringList);
    list.* = .{ ._items = items, ._arena = arena };
    self._ancestors = list;
    var note: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&note, "n={d}", .{n}) catch "n";
    @import("../sdk_trace.zig").tapCall("location.ancestorOrigins", "", detail);
    return list;
}

pub fn acquireRef(self: *Location) void {
    self._rc.acquire();
}

pub fn releaseRef(self: *Location, page: *Page) void {
    self._rc.release(self, page);
}

pub fn getPathname(self: *const Location) []const u8 {
    return self._url.getPathname();
}

pub fn getProtocol(self: *const Location) []const u8 {
    return self._url.getProtocol();
}

pub fn getHostname(self: *const Location) []const u8 {
    return self._url.getHostname();
}

pub fn getHost(self: *const Location) []const u8 {
    return self._url.getHost();
}

pub fn getPort(self: *const Location) []const u8 {
    return self._url.getPort();
}

pub fn getOrigin(self: *const Location, exec: *const js.Execution) ![]const u8 {
    // rust-url serializes about:blank / about:srcdoc as "null". A child
    // browsing context still inherits its creator origin (Chrome:
    // iframe.contentWindow.location.origin === parent.origin). Collectors
    // compare the two and treat a mismatch as a broken frame.
    const raw = try self._url.getOrigin(exec);
    if (std.mem.eql(u8, raw, "null")) {
        if (exec.origin()) |inherited| return inherited;
    }
    return raw;
}

pub fn getSearch(self: *const Location, exec: *const js.Execution) ![]const u8 {
    return self._url.getSearch(exec);
}

pub fn getHash(self: *const Location) []const u8 {
    return self._url.getHash();
}

pub fn setPathname(_: *const Location, pathname: []const u8, frame: *Frame) !void {
    const new_url = try U.setPathname(frame.url, pathname, frame.call_arena);
    return frame.scheduleNavigation(new_url, .{
        .reason = .script,
        .kind = .{ .push = null },
    }, .{ .script = frame });
}

pub fn setSearch(_: *const Location, search: []const u8, frame: *Frame) !void {
    const new_url = try U.setSearch(frame.url, search, frame.call_arena);
    return frame.scheduleNavigation(new_url, .{
        .reason = .script,
        .kind = .{ .push = null },
    }, .{ .script = frame });
}

pub fn setHash(_: *const Location, hash: []const u8, frame: *Frame) !void {
    const old_url = frame.url;
    const base_end = std.mem.indexOfScalar(u8, old_url, '#') orelse old_url.len;
    // Includes the leading '#'; empty when the URL has no fragment.
    const old_fragment = old_url[base_end..];

    const normalized_hash: []const u8 = blk: {
        if (hash.len == 0) {
            break :blk "";
        } else if (hash[0] == '#') {
            break :blk hash;
        }
        // Scratch only: scheduleNavigation dupes the URL into its own arena
        // synchronously, so the local arena suffices.
        break :blk try std.fmt.allocPrint(frame.local_arena, "#{s}", .{hash});
    };

    // Per the Location hash setter, when the fragment doesn't change no
    // navigation happens at all — in particular `location.hash = ""` on a
    // fragment-less URL must not turn into a same-URL reload.
    if (std.mem.eql(u8, old_fragment, normalized_hash)) {
        return;
    }

    const target_url = if (normalized_hash.len == 0) old_url[0..base_end] else normalized_hash;

    return frame.scheduleNavigation(target_url, .{
        .reason = .script,
        .kind = .{ .replace = null },
    }, .{ .script = frame });
}

fn holdScriptNav() bool {
    const v = std.c.getenv("LP_HOLD_NAV") orelse return false;
    return v[0] != 0 and v[0] != '0';
}

pub fn assign(self: *const Location, url: [:0]const u8, frame: *Frame) !void {
    if (holdScriptNav()) {
        @import("../sdk_trace.zig").tapCall("location.assign", "", "held");
        return;
    }
    if (frame.sandboxDeniesTopNavigation(self._frame)) return error.SecurityError;
    // Resolve against the caller. Navigate the browsing context that owns
    // this Location, which is what `other.location.href = url` does.
    return frame.scheduleNavigation(url, .{ .reason = .script, .kind = .{ .push = null } }, .{ .script = self._frame });
}

pub fn replace(self: *const Location, url: [:0]const u8, frame: *Frame) !void {
    const qmark = std.mem.indexOfScalar(u8, url, '?');
    const qlen: usize = if (qmark) |i| url.len - i - 1 else 0;
    if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_NAV replace tick={d} ulen={d} qlen={d}\n", .{ @import("../sdk_trace.zig").tick, url.len, qlen });
    if (holdScriptNav()) {
        var buf: [24]u8 = undefined;
        const detail = std.fmt.bufPrint(&buf, "held@{d}", .{@import("../sdk_trace.zig").tick}) catch "held";
        @import("../sdk_trace.zig").tapCall("location.replace", "", detail);
        return;
    }
    if (frame.sandboxDeniesTopNavigation(self._frame)) return error.SecurityError;
    return frame.scheduleNavigation(url, .{ .reason = .script, .kind = .{ .replace = null } }, .{ .script = self._frame });
}

pub fn reload(_: *const Location, frame: *Frame) !void {
    if (holdScriptNav()) {
        @import("../sdk_trace.zig").tapCall("location.reload", "", "held");
        return;
    }
    return frame.scheduleNavigation(frame.url, .{ .reason = .script, .kind = .reload }, .{ .script = frame });
}

pub fn toString(self: *const Location, exec: *const js.Execution) ![]const u8 {
    return self._url.toString(exec);
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Location);

    pub const Meta = struct {
        pub const name = "Location";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const toString = bridge.function(Location.toString, .{});
    pub const href = bridge.accessor(Location.toString, setHref, .{});
    fn setHref(self: *const Location, url: [:0]const u8, frame: *Frame) !void {
        return self.assign(url, frame);
    }

    pub const search = bridge.accessor(Location.getSearch, Location.setSearch, .{});
    pub const hash = bridge.accessor(Location.getHash, Location.setHash, .{});
    pub const pathname = bridge.accessor(Location.getPathname, Location.setPathname, .{});
    pub const hostname = bridge.accessor(Location.getHostname, null, .{});
    pub const host = bridge.accessor(Location.getHost, null, .{});
    pub const port = bridge.accessor(Location.getPort, null, .{});
    pub const origin = bridge.accessor(Location.getOrigin, null, .{});
    pub const protocol = bridge.accessor(Location.getProtocol, null, .{});
    pub const ancestorOrigins = bridge.accessor(Location.getAncestorOrigins, null, .{});
    pub const assign = bridge.function(Location.assign, .{});
    pub const replace = bridge.function(Location.replace, .{});
    pub const reload = bridge.function(Location.reload, .{});
};
