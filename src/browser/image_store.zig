const std = @import("std");

const Allocator = std.mem.Allocator;

pub const Entry = struct {
    bytes: []const u8,
    mime: []const u8,
    width: u32,
    height: u32,
};

/// URL → first response body. Page-arena backed; reset with the page.
pub const Store = struct {
    map: std.StringHashMapUnmanaged(Entry) = .empty,
    pending: std.StringHashMapUnmanaged(void) = .empty,

    pub fn get(self: *const Store, url: []const u8) ?Entry {
        return self.map.get(url);
    }

    pub fn contains(self: *const Store, url: []const u8) bool {
        return self.map.contains(url) or self.pending.contains(url);
    }

    pub fn markPending(self: *Store, allocator: Allocator, url: []const u8) !void {
        if (self.contains(url)) return;
        const key = try allocator.dupe(u8, url);
        errdefer allocator.free(key);
        try self.pending.put(allocator, key, {});
    }

    pub fn clearPending(self: *Store, url: []const u8) void {
        _ = self.pending.remove(url);
    }

    pub fn put(self: *Store, allocator: Allocator, url: []const u8, entry: Entry) !void {
        _ = self.pending.remove(url);
        if (self.map.contains(url)) return;
        const key = try allocator.dupe(u8, url);
        errdefer allocator.free(key);
        try self.map.put(allocator, key, entry);
    }
};
