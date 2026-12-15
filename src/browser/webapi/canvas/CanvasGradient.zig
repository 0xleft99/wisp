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

const js = @import("../../js/js.zig");

const Execution = js.Execution;

/// Coordinates are in the user space of the drawing operation.
const CanvasGradient = @This();
const RGBA = @import("../../color.zig").RGBA;
const Stop = struct { offset: f64, color: RGBA };
pub const Kind = enum { linear, radial, conic };
kind: Kind,
geometry: [6]f64,
stops: std.ArrayList(Stop) = .empty,

pub fn init(kind: Kind, geometry: [6]f64, exec: *const Execution) !*CanvasGradient {
    for (geometry) |v| if (!std.math.isFinite(v)) return error.NotSupported;
    if (kind == .radial and (geometry[2] < 0 or geometry[5] < 0)) return error.IndexSizeError;
    return exec._factory.create(CanvasGradient{ .kind = kind, .geometry = geometry });
}

pub fn addColorStop(self: *CanvasGradient, offset: f64, color: []const u8, exec: *const Execution) !void {
    if (!(offset >= 0 and offset <= 1)) return error.IndexSizeError;
    const rgba = RGBA.parse(color) catch return error.SyntaxError;
    if (self.stops.items.len >= 4096) return error.QuotaExceeded;
    var lo: usize = 0;
    var hi = self.stops.items.len;
    while (lo < hi) {
        const mid = lo + (hi - lo) / 2;
        if (self.stops.items[mid].offset <= offset) lo = mid + 1 else hi = mid;
    }
    try self.stops.insert(exec.arena, lo, .{ .offset = offset, .color = rgba });
}

fn parameter(self: *const CanvasGradient, x: f64, y: f64) ?f64 {
    const g = self.geometry;
    const u = x - g[0];
    const v = y - g[1];
    switch (self.kind) {
        .linear => {
            const dx = g[2] - g[0];
            const dy = g[3] - g[1];
            const norm = dx * dx + dy * dy;
            return if (norm == 0) null else (u * dx + v * dy) / norm;
        },
        .conic => return @mod(std.math.atan2(v, u) - g[2], std.math.tau) / std.math.tau,
        .radial => {
            const dx = g[3] - g[0];
            const dy = g[4] - g[1];
            const dr = g[5] - g[2];
            const a = dx * dx + dy * dy - dr * dr;
            const b = -2 * (u * dx + v * dy + g[2] * dr);
            const c = u * u + v * v - g[2] * g[2];
            if (a == 0) return if (b == 0) null else -c / b;
            const d = b * b - 4 * a * c;
            if (d < 0) return null;
            const t1 = (-b + @sqrt(d)) / (2 * a);
            const t2 = (-b - @sqrt(d)) / (2 * a);
            const last = @max(t1, t2);
            const first = @min(t1, t2);
            if (g[2] + last * dr >= 0) return last;
            return if (g[2] + first * dr >= 0) first else null;
        },
    }
}

fn mix(a: u8, b: u8, t: f64) u8 {
    return @intFromFloat(@round(@as(f64, @floatFromInt(a)) * (1 - t) + @as(f64, @floatFromInt(b)) * t));
}

pub fn sample(self: *const CanvasGradient, x: f64, y: f64) [4]u8 {
    const stops = self.stops.items;
    if (stops.len == 0) return @splat(0);
    const t = self.parameter(x, y) orelse return @splat(0);
    if (!std.math.isFinite(t)) return @splat(0);
    var lo: usize = 0;
    var hi = stops.len;
    while (lo < hi) {
        const mid = lo + (hi - lo) / 2;
        if (stops[mid].offset <= t) lo = mid + 1 else hi = mid;
    }
    const a = stops[lo -| 1];
    const b = stops[@min(lo, stops.len - 1)];
    const v = if (b.offset == a.offset) 0 else std.math.clamp((t - a.offset) / (b.offset - a.offset), 0, 1);
    return .{ mix(a.color.r, b.color.r, v), mix(a.color.g, b.color.g, v), mix(a.color.b, b.color.b, v), mix(a.color.a, b.color.a, v) };
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(CanvasGradient);

    pub const Meta = struct {
        pub const name = "CanvasGradient";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const addColorStop = bridge.function(CanvasGradient.addColorStop, .{});
};
