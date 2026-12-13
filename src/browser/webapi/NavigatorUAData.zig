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

const builtin = @import("builtin");
const std = @import("std");

const Config = @import("../../Config.zig");
const js = @import("../js/js.zig");
const fingerprint = @import("../fingerprint.zig");
const Execution = js.Execution;

const NavigatorUAData = @This();

_pad: bool = false,

const Brand = struct {
    brand: []const u8,
    version: []const u8,
};

pub fn getBrands(_: *const NavigatorUAData) []const Brand {
    if (fingerprint.get()) |snap| {
        const fp_brands = snap.brands();
        if (fp_brands.len > 0) return fpBrandList(fp_brands, .short);
    }
    return brandList();
}

pub fn getMobile(_: *const NavigatorUAData) bool {
    if (fingerprint.get()) |snap| {
        if (snap.boolVal(.mobile)) |v| return v;
    }
    return false;
}

pub fn getPlatform(_: *const NavigatorUAData) []const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.ua_platform)) |v| return v;
    }
    return uaPlatform();
}

pub fn toJSON(self: *const NavigatorUAData) struct {
    brands: []const Brand,
    mobile: bool,
    platform: []const u8,
} {
    return .{
        .mobile = self.getMobile(),
        .brands = self.getBrands(),
        .platform = self.getPlatform(),
    };
}

pub fn getHighEntropyValues(self: *const NavigatorUAData, hints: []const []const u8, exec: *const Execution) !js.Promise {
    // Chrome always returns brands, mobile and platform. Other members appear
    // only when this call's hint list names them.
    var hint_buf: [80]u8 = undefined;
    var hint_len: usize = 0;
    for (hints) |hint| {
        if (hint_len + hint.len + 1 >= hint_buf.len) break;
        if (hint_len > 0) {
            hint_buf[hint_len] = ',';
            hint_len += 1;
        }
        @memcpy(hint_buf[hint_len..][0..hint.len], hint);
        hint_len += hint.len;
    }

    const local = exec.js.local.?;
    const obj = local.newObject();
    const brands = self.getBrands();
    if (try obj.set("brands", brands, .{}) == false) return error.CreateObjectFailure;
    if (try obj.set("mobile", self.getMobile(), .{}) == false) return error.CreateObjectFailure;
    const platform = self.getPlatform();
    if (try obj.set("platform", platform, .{}) == false) return error.CreateObjectFailure;

    const snap = fingerprint.get();
    const full_list = if (snap) |s|
        (if (s.brands().len > 0) fpBrandList(s.brands(), .full) else brands)
    else
        brands;

    var shown: [180]u8 = undefined;
    var shown_len: usize = 0;
    appendField(&shown, &shown_len, "platform", platform);

    if (hintNamed(hints, "architecture")) {
        const v = if (snap) |s| (s.str(.architecture) orelse uaArchitecture()) else uaArchitecture();
        if (try obj.set("architecture", v, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "arch", v);
    }
    if (hintNamed(hints, "bitness")) {
        const v = if (snap) |s| (s.str(.bitness) orelse uaBitness()) else uaBitness();
        if (try obj.set("bitness", v, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "bit", v);
    }
    if (hintNamed(hints, "model")) {
        const v = if (snap) |s| (s.str(.model) orelse "") else "";
        if (try obj.set("model", v, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "model", v);
    }
    if (hintNamed(hints, "platformVersion")) {
        const v = if (snap) |s| (s.str(.platform_version) orelse "") else "";
        if (try obj.set("platformVersion", v, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "pv", v);
    }
    if (hintNamed(hints, "uaFullVersion")) {
        const v = uaFullVersion(snap, full_list);
        if (try obj.set("uaFullVersion", v, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "uv", v);
    }
    if (hintNamed(hints, "fullVersionList")) {
        if (try obj.set("fullVersionList", full_list, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "full", uaFullVersion(snap, full_list));
    }
    if (hintNamed(hints, "wow64")) {
        const on = if (snap) |s| (s.boolVal(.wow64) orelse false) else false;
        if (try obj.set("wow64", on, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "wow64", if (on) "1" else "0");
    }
    // Chrome 153/155 omit a singular `formFactor` hint. The challenge asks
    // for it anyway; adding `formFactor: "Desktop"` is an extra key.
    if (hintNamed(hints, "formFactors")) {
        const one = [_][]const u8{formFactorValue(snap)};
        if (try obj.set("formFactors", one, .{}) == false) return error.CreateObjectFailure;
        appendField(&shown, &shown_len, "ffs", one[0]);
    }

    @import("../sdk_trace.zig").tapCall("ua.high", hint_buf[0..hint_len], shown[0..shown_len]);
    return local.resolvePromise(obj.toValue());
}

fn hintNamed(hints: []const []const u8, name: []const u8) bool {
    for (hints) |hint| {
        if (std.mem.eql(u8, hint, name)) return true;
    }
    return false;
}

fn formFactorValue(snap: ?*const fingerprint.Snapshot) []const u8 {
    if (snap) |s| {
        if (s.str(.form_factor)) |v| {
            if (v.len > 0) return v;
        }
    }
    return "Desktop";
}

fn appendField(buf: []u8, len: *usize, key: []const u8, val: []const u8) void {
    if (len.* > 0 and len.* < buf.len) {
        buf[len.*] = ' ';
        len.* += 1;
    }
    if (len.* + key.len + 1 >= buf.len) return;
    @memcpy(buf[len.*..][0..key.len], key);
    len.* += key.len;
    buf[len.*] = '=';
    len.* += 1;
    const n = @min(val.len, buf.len - len.*);
    @memcpy(buf[len.*..][0..n], val[0..n]);
    len.* += n;
}

const VersionKind = enum { short, full };

fn fpBrandList(src: []const fingerprint.Brand, kind: VersionKind) []const Brand {
    const dest = switch (kind) {
        .short => &scratch_brands,
        .full => &scratch_full_brands,
    };
    const n = @min(src.len, dest.len);
    for (src[0..n], 0..) |b, i| {
        dest[i] = .{
            .brand = b.brand,
            .version = switch (kind) {
                .short => shortVersion(b.version),
                .full => b.version,
            },
        };
    }
    return dest[0..n];
}

fn shortVersion(v: []const u8) []const u8 {
    if (std.mem.indexOfScalar(u8, v, '.')) |i| return v[0..i];
    return v;
}

fn isGreaseBrand(brand: []const u8) bool {
    return std.mem.indexOf(u8, brand, "Not") != null;
}

fn uaFullVersion(snap: ?*const fingerprint.Snapshot, brands: []const Brand) []const u8 {
    if (snap) |s| {
        if (s.str(.ua_full_version)) |v| {
            if (v.len > 0 and !std.mem.eql(u8, v, "8") and !std.mem.eql(u8, v, "8.0.0.0")) {
                return v;
            }
        }
        for (s.brands()) |b| {
            if (!isGreaseBrand(b.brand) and b.version.len > 0) return b.version;
        }
    }
    for (brands) |b| {
        if (!isGreaseBrand(b.brand) and b.version.len > 0) return b.version;
    }
    return "1.0.0.0";
}

var scratch_brands: [8]Brand = undefined;
var scratch_full_brands: [8]Brand = undefined;

fn brandList() []const Brand {
    const out = comptime blk: {
        const src = &Config.HttpHeaders.brands;
        var arr: [src.len]Brand = undefined;
        for (src, 0..) |b, i| {
            arr[i] = .{ .brand = b.brand, .version = b.full_version };
        }
        const final = arr;
        break :blk final;
    };
    return &out;
}

fn uaPlatform() []const u8 {
    return switch (builtin.os.tag) {
        .macos => "macOS",
        .windows => "Windows",
        .linux => "Linux",
        .freebsd => "FreeBSD",
        else => "Unknown",
    };
}

fn uaArchitecture() []const u8 {
    return switch (builtin.cpu.arch) {
        .x86, .x86_64 => "x86",
        .aarch64, .aarch64_be, .arm, .armeb => "arm",
        else => "",
    };
}

fn uaBitness() []const u8 {
    return switch (builtin.cpu.arch) {
        .x86_64, .aarch64, .aarch64_be, .powerpc64, .powerpc64le, .riscv64 => "64",
        else => "32",
    };
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(NavigatorUAData);

    pub const Meta = struct {
        pub const name = "NavigatorUAData";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
        pub const empty_with_no_proto = true;
    };

    pub const brands = bridge.accessor(NavigatorUAData.getBrands, null, .{});
    pub const mobile = bridge.accessor(NavigatorUAData.getMobile, null, .{});
    pub const platform = bridge.accessor(NavigatorUAData.getPlatform, null, .{});
    pub const toJSON = bridge.function(NavigatorUAData.toJSON, .{});
    pub const getHighEntropyValues = bridge.function(NavigatorUAData.getHighEntropyValues, .{});
};
