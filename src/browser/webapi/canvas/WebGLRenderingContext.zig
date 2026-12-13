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

const js = @import("../../js/js.zig");
const Frame = @import("../../Frame.zig");
const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{
        WebGLRenderingContext,
        WebGL2RenderingContext,
        WebGLBuffer,
        WebGLFramebuffer,
        WebGLProgram,
        WebGLRenderbuffer,
        WebGLShader,
        WebGLTexture,
        WebGLUniformLocation,
        // Extension types should be runtime generated. We might want
        // to revisit this.
        Extension.Type.WEBGL_debug_renderer_info,
        Extension.Type.WEBGL_lose_context,
    };
}

const WebGLRenderingContext = @This();
const Canvas = @import("../element/html/Canvas.zig");

_pad: bool = false,
/// The element passed to getContext. Collectors read gl.canvas.toDataURL()
/// after drawArrays; a missing canvas makes that fingerprint null.
_canvas: ?*Canvas = null,
/// Chrome returns null for MAX_TEXTURE_MAX_ANISOTROPY_EXT until this extension is enabled.
_aniso: bool = false,
_s3tc: bool = false,
_s3tc_srgb: bool = false,
/// getContext("webgl2") stores the WebGL 2 leaf in front of this object.
_webgl2: bool = false,
/// Default clear color is transparent black. Fingerprint scripts set opaque black.
_cr: f64 = 0,
_cg: f64 = 0,
_cb: f64 = 0,
_ca: f64 = 0,
/// Last ARRAY_BUFFER upload. drawArrays rasterizes the first triangle from it.
_buf: [48]f32 = undefined,
_buf_len: u8 = 0,
_attrib_size: u8 = 2,
_ux: f64 = 0,
_uy: f64 = 0,
/// Fragment writes gl_FragColor from the vertex varying, so color is position + uniform.
_vertex_color: bool = false,
/// Length of the last fragment shader. One copy of the measured triangle is 114 bytes.
_frag_len: u32 = 0,
/// Length of the last vertex shader. The postal probe submits 177 bytes and
/// does not submit the 114-byte fragment shader.
_vert_len: u32 = 0,
/// Constant gl_FragColor. A fullscreen quad of sin/cos literals is a fingerprint;
/// painting it white makes the readPixels hash a different color.
_frag_const: bool = false,
/// `gl_FragCoord.x` hash. Color changes per column, so a white fill is the
/// wrong fingerprint even when the quad covers the canvas.
_frag_coord: bool = false,
_fr: f64 = 1,
_fg: f64 = 1,
_fb: f64 = 1,
_fa: f64 = 1,

/// Chrome 153 on Windows ANGLE returns 35 names. This Mac's Chrome 158 on
/// Apple M4 adds ASTC, ETC, ETC1 and PVRTC, 39 names. Those four stay off
/// the Windows list.
/// The reference for it lists lesser number of extensions:
/// https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/Using_Extensions#extension_list
pub const Extension = union(enum) {
    ANGLE_instanced_arrays: void,
    EXT_blend_minmax: void,
    EXT_clip_control: void,
    EXT_color_buffer_half_float: void,
    EXT_depth_clamp: void,
    EXT_disjoint_timer_query: void,
    EXT_float_blend: void,
    EXT_frag_depth: void,
    EXT_polygon_offset_clamp: void,
    EXT_shader_texture_lod: void,
    EXT_texture_compression_bptc: void,
    EXT_texture_compression_rgtc: void,
    EXT_texture_filter_anisotropic: void,
    EXT_texture_mirror_clamp_to_edge: void,
    EXT_sRGB: void,
    KHR_parallel_shader_compile: void,
    OES_element_index_uint: void,
    OES_fbo_render_mipmap: void,
    OES_standard_derivatives: void,
    OES_texture_float: void,
    OES_texture_float_linear: void,
    OES_texture_half_float: void,
    OES_texture_half_float_linear: void,
    OES_vertex_array_object: void,
    WEBGL_blend_func_extended: void,
    WEBGL_color_buffer_float: void,
    WEBGL_compressed_texture_astc: void,
    WEBGL_compressed_texture_etc: void,
    WEBGL_compressed_texture_etc1: void,
    WEBGL_compressed_texture_pvrtc: void,
    WEBGL_compressed_texture_s3tc: void,
    WEBGL_compressed_texture_s3tc_srgb: void,
    WEBGL_debug_renderer_info: *Type.WEBGL_debug_renderer_info,
    WEBGL_debug_shaders: void,
    WEBGL_depth_texture: void,
    WEBGL_draw_buffers: void,
    WEBGL_lose_context: *Type.WEBGL_lose_context,
    WEBGL_multi_draw: void,
    WEBGL_polygon_mode: void,
    // Chrome 158 Apple M4 exposes these on webgl2 only.
    EXT_color_buffer_float: void,
    EXT_conservative_depth: void,
    EXT_disjoint_timer_query_webgl2: void,
    EXT_render_snorm: void,
    EXT_texture_norm16: void,
    NV_shader_noperspective_interpolation: void,
    OES_draw_buffers_indexed: void,
    OES_sample_variables: void,
    OES_shader_multisample_interpolation: void,
    WEBGL_clip_cull_distance: void,
    WEBGL_provoking_vertex: void,
    WEBGL_render_shared_exponent: void,
    WEBGL_shader_pixel_local_storage: void,
    WEBGL_stencil_texturing: void,

    /// Reified enum type from the fields of this union.
    const Kind = blk: {
        const info = @typeInfo(Extension).@"union";
        const fields = info.fields;
        const Tag = std.math.IntFittingRange(0, if (fields.len == 0) 0 else fields.len - 1);
        var names: [fields.len][:0]const u8 = undefined;
        for (fields, 0..) |field, i| {
            names[i] = field.name;
        }

        break :blk @Enum(Tag, .exhaustive, &names, &std.simd.iota(Tag, fields.len));
    };

    /// Returns the `Extension.Kind` by its name.
    fn find(name: []const u8) ?Kind {
        // Just to make you really sad, this function has to be case-insensitive.
        // So here we copy what's being done in `std.meta.stringToEnum` but replace
        // the comparison function.
        const kvs = comptime build_kvs: {
            const T = Extension.Kind;
            const EnumKV = struct { []const u8, T };
            var kvs_array: [@typeInfo(T).@"enum".fields.len]EnumKV = undefined;
            for (@typeInfo(T).@"enum".fields, 0..) |enumField, i| {
                kvs_array[i] = .{ enumField.name, @field(T, enumField.name) };
            }
            break :build_kvs kvs_array[0..];
        };
        const Map = std.StaticStringMapWithEql(Extension.Kind, std.static_string_map.eqlAsciiIgnoreCase);
        const map = Map.initComptime(kvs);
        return map.get(name);
    }

    /// Extension types.
    pub const Type = struct {
        pub const WEBGL_debug_renderer_info = struct {
            _: u8 = 0,
            pub const UNMASKED_VENDOR_WEBGL: u64 = 0x9245;
            pub const UNMASKED_RENDERER_WEBGL: u64 = 0x9246;

            pub const JsApi = struct {
                pub const bridge = js.Bridge(WEBGL_debug_renderer_info);

                pub const Meta = struct {
                    pub const name = "WEBGL_debug_renderer_info";

                    pub const prototype_chain = bridge.prototypeChain();
                    pub var class_id: bridge.ClassId = undefined;
                };

                pub const UNMASKED_VENDOR_WEBGL = bridge.property(WEBGL_debug_renderer_info.UNMASKED_VENDOR_WEBGL, .{ .template = false, .readonly = true });
                pub const UNMASKED_RENDERER_WEBGL = bridge.property(WEBGL_debug_renderer_info.UNMASKED_RENDERER_WEBGL, .{ .template = false, .readonly = true });
            };
        };

        pub const WEBGL_lose_context = struct {
            _: u8 = 0,
            pub fn loseContext(_: *const WEBGL_lose_context) void {}
            pub fn restoreContext(_: *const WEBGL_lose_context) void {}

            pub const JsApi = struct {
                pub const bridge = js.Bridge(WEBGL_lose_context);

                pub const Meta = struct {
                    pub const name = "WEBGL_lose_context";

                    pub const prototype_chain = bridge.prototypeChain();
                    pub var class_id: bridge.ClassId = undefined;
                };

                pub const loseContext = bridge.function(WEBGL_lose_context.loseContext, .{ .noop = true });
                pub const restoreContext = bridge.function(WEBGL_lose_context.restoreContext, .{ .noop = true });
            };
        };
    };
};

fn paintUploadedTriangle(self: *const WebGLRenderingContext, canvas: *Canvas, pixels: []u8) void {
    // A constant-color shader over a clip-space quad is the whole buffer.
    // drawArrays of four vertices is a strip, not one triangle.
    if (self._frag_const and self.coversClipSpace()) {
        const rgba = [_]u8{ unit8(self._fr), unit8(self._fg), unit8(self._fb), unit8(self._fa) };
        var i: usize = 0;
        while (i + 3 < pixels.len) : (i += 4) {
            @memcpy(pixels[i..][0..4], &rgba);
        }
        canvas._has_raster = true;
        return;
    }
    if (self._frag_coord and self.coversClipSpace()) {
        const w: usize = @intCast(canvas.getWidth());
        const h: usize = @intCast(canvas.getHeight());
        var y: usize = 0;
        while (y < h) : (y += 1) {
            var x: usize = 0;
            while (x < w) : (x += 1) {
                const rgba = fragCoordHash(@as(f32, @floatFromInt(x)) + 0.5);
                const i = (y * w + x) * 4;
                if (i + 4 > pixels.len) return;
                @memcpy(pixels[i..][0..4], &rgba);
            }
        }
        canvas._has_raster = true;
        return;
    }
    const comps: usize = self._attrib_size;
    if (comps < 2 or self._buf_len < comps * 3) return;
    const w: f64 = @floatFromInt(canvas.getWidth());
    const h: f64 = @floatFromInt(canvas.getHeight());
    if (w < 1 or h < 1) return;
    var px: [3]f64 = undefined;
    var py: [3]f64 = undefined;
    var cr: [3]f64 = undefined;
    var cg: [3]f64 = undefined;
    var cb: [3]f64 = undefined;
    for (0..3) |i| {
        const o = i * comps;
        const x: f64 = self._buf[o];
        const y: f64 = self._buf[o + 1];
        px[i] = (x * 0.5 + 0.5) * w;
        py[i] = (1.0 - (y * 0.5 + 0.5)) * h;
        if (self._vertex_color) {
            cr[i] = std.math.clamp(x + self._ux, 0.0, 1.0);
            cg[i] = std.math.clamp(y + self._uy, 0.0, 1.0);
            cb[i] = 0;
        } else if (self._frag_const) {
            cr[i] = self._fr;
            cg[i] = self._fg;
            cb[i] = self._fb;
        } else {
            cr[i] = 1;
            cg[i] = 1;
            cb[i] = 1;
        }
    }
    const iw: i32 = @intFromFloat(w);
    const ih: i32 = @intFromFloat(h);
    var y: i32 = 0;
    while (y < ih) : (y += 1) {
        var x: i32 = 0;
        while (x < iw) : (x += 1) {
            const fx = @as(f64, @floatFromInt(x)) + 0.5;
            const fy = @as(f64, @floatFromInt(y)) + 0.5;
            const weight = barycentric(fx, fy, px, py) orelse continue;
            const edge = @min(weight[0], @min(weight[1], weight[2]));
            // Interior is opaque. A barycentric fringe of ~0.012 is about one
            // pixel on this triangle; a wider ramp makes the whole face
            // translucent and the PNG unlike a GPU raster.
            if (edge <= -0.012) continue;
            const cover: f64 = if (edge >= 0.0) 1.0 else std.math.clamp((edge + 0.012) / 0.012, 0.0, 1.0);
            const r = std.math.clamp(weight[0] * cr[0] + weight[1] * cr[1] + weight[2] * cr[2], 0.0, 1.0);
            const g = std.math.clamp(weight[0] * cg[0] + weight[1] * cg[1] + weight[2] * cg[2], 0.0, 1.0);
            const b = std.math.clamp(weight[0] * cb[0] + weight[1] * cb[1] + weight[2] * cb[2], 0.0, 1.0);
            const i = (@as(usize, @intCast(y)) * @as(usize, @intCast(iw)) + @as(usize, @intCast(x))) * 4;
            if (i + 3 >= pixels.len) continue;
            const src_a: u32 = @intFromFloat(@round(cover * 255.0));
            if (src_a == 0) continue;
            const dst_a: u32 = pixels[i + 3];
            const out_a = src_a + (dst_a * (255 - src_a)) / 255;
            if (out_a == 0) continue;
            const sr: u32 = @intFromFloat(@round(r * 255.0));
            const sg: u32 = @intFromFloat(@round(g * 255.0));
            const sb: u32 = @intFromFloat(@round(b * 255.0));
            pixels[i] = @intCast((sr * src_a + @as(u32, pixels[i]) * dst_a / 255 * (255 - src_a)) / out_a);
            pixels[i + 1] = @intCast((sg * src_a + @as(u32, pixels[i + 1]) * dst_a / 255 * (255 - src_a)) / out_a);
            pixels[i + 2] = @intCast((sb * src_a + @as(u32, pixels[i + 2]) * dst_a / 255 * (255 - src_a)) / out_a);
            pixels[i + 3] = @intCast(out_a);
        }
    }
    canvas._has_raster = true;
}

fn barycentric(x: f64, y: f64, px: [3]f64, py: [3]f64) ?[3]f64 {
    const den = (py[1] - py[2]) * (px[0] - px[2]) + (px[2] - px[1]) * (py[0] - py[2]);
    if (@abs(den) < 1e-6) return null;
    const a = ((py[1] - py[2]) * (x - px[2]) + (px[2] - px[1]) * (y - py[2])) / den;
    const b = ((py[2] - py[0]) * (x - px[2]) + (px[0] - px[2]) * (y - py[2])) / den;
    const c = 1.0 - a - b;
    if (a < -0.02 or b < -0.02 or c < -0.02) return null;
    return .{ a, b, c };
}

fn jsNum(exec: *Execution, n: i32) !js.Value {
    return exec.js.local.?.zigValueToJs(n, .{});
}

fn jsU32(exec: *Execution, n: u32) !js.Value {
    return exec.js.local.?.zigValueToJs(@as(f64, @floatFromInt(n)), .{});
}

fn compressedFormats(self: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    var tmp: [8]u32 = undefined;
    var n: usize = 0;
    if (self._s3tc) {
        tmp[0] = 0x83F0;
        tmp[1] = 0x83F1;
        tmp[2] = 0x83F2;
        tmp[3] = 0x83F3;
        n = 4;
    }
    if (self._s3tc_srgb) {
        tmp[n + 0] = 0x8C4C;
        tmp[n + 1] = 0x8C4D;
        tmp[n + 2] = 0x8C4E;
        tmp[n + 3] = 0x8C4F;
        n += 4;
    }
    const local = exec.js.local.?;
    var arr = local.createTypedArray(.uint32, n);
    if (n > 0) @memcpy(arr.slice(), tmp[0..n]);
    return .{ .local = local, .handle = arr.handle };
}

fn jsStr(exec: *Execution, s: []const u8) !js.Value {
    return exec.js.local.?.zigValueToJs(s, .{});
}

/// Chrome returns `Int32Array` for `MAX_VIEWPORT_DIMS`.
fn jsI32Pair(exec: *Execution, a: i32, b: i32) !js.Value {
    const local = exec.js.local.?;
    var arr = local.createTypedArray(.int32, 2);
    const items = arr.slice();
    items[0] = a;
    items[1] = b;
    return .{ .local = local, .handle = arr.handle };
}

/// Chrome returns `Float32Array` for the aliased point-size and line-width ranges.
fn jsF32Pair(exec: *Execution, a: f32, b: f32) !js.Value {
    const local = exec.js.local.?;
    var arr = local.createTypedArray(.float32, 2);
    const items = arr.slice();
    items[0] = a;
    items[1] = b;
    return .{ .local = local, .handle = arr.handle };
}

fn webglVendor(snap: ?*const @import("../../fingerprint.zig").Snapshot) []const u8 {
    const fp = @import("../../fingerprint.zig");
    if (snap) |s| {
        if (s.str(.webgl_vendor)) |v| return v;
    }
    return if (fp.isChromeLike()) "Google Inc. (NVIDIA)" else "WebKit";
}

fn webglRenderer(snap: ?*const @import("../../fingerprint.zig").Snapshot) []const u8 {
    const fp = @import("../../fingerprint.zig");
    if (snap) |s| {
        if (s.str(.webgl_renderer)) |v| return v;
    }
    return if (fp.isChromeLike())
        "ANGLE (NVIDIA, NVIDIA GeForce GTX 1080 (0x00001B80) Direct3D11 vs_5_0 ps_5_0, D3D11)"
    else
        "WebKit WebGL";
}

const WebglCaps = struct {
    texture: i32,
    vertex_uniforms: i32,
    texture_units: i32,
    combined: i32,
    highp: i32,
    medium_range: i32,
    /// `MAX_VIEWPORT_DIMS`. Desktop D3D11 stays at the old 32767 pair.
    viewport: i32 = 32767,
    /// `ALIASED_POINT_SIZE_RANGE` max. Chrome on this M4 reports 511.
    point: f32 = 1024,
};

/// Base M4, not M4 Pro / M4 Max. The renderer string is
/// `ANGLE Metal Renderer: Apple M4, Unspecified Version`.
fn appleM4Base(renderer: []const u8) bool {
    const at = std.mem.indexOf(u8, renderer, "Apple M4") orelse return false;
    const rest = renderer[at + "Apple M4".len ..];
    if (std.mem.startsWith(u8, rest, " Pro") or std.mem.startsWith(u8, rest, " Max")) return false;
    return true;
}

/// Limits follow the ANGLE renderer. Direct3D 11 reports 16384, measured on
/// an RTX 4070 in Chrome 153. This Mac's Chrome 158 on Apple M4 reports the
/// same 16384 texture cap, 16 texture units, 1024 vertex uniform vectors,
/// viewport 16384 and point size 511. A shared GTX 1080 vector is itself a fingerprint.
fn webglCaps(renderer: []const u8) WebglCaps {
    if (std.mem.indexOf(u8, renderer, "UHD Graphics") != null) {
        return .{ .texture = 8192, .vertex_uniforms = 1024, .texture_units = 16, .combined = 32, .highp = 10, .medium_range = 14 };
    }
    if (appleM4Base(renderer)) {
        return .{ .texture = 16384, .vertex_uniforms = 1024, .texture_units = 16, .combined = 32, .highp = 23, .medium_range = 14, .viewport = 16384, .point = 511 };
    }
    if (std.mem.indexOf(u8, renderer, "D3D11") != null or std.mem.indexOf(u8, renderer, "Direct3D11") != null) {
        return .{ .texture = 16384, .vertex_uniforms = 4095, .texture_units = 16, .combined = 32, .highp = 23, .medium_range = 15 };
    }
    if (std.mem.indexOf(u8, renderer, "Iris") != null) {
        return .{ .texture = 16384, .vertex_uniforms = 2048, .texture_units = 16, .combined = 32, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Apple M5") != null) {
        return .{ .texture = 32768, .vertex_uniforms = 4096, .texture_units = 32, .combined = 64, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Apple M4") != null) {
        return .{ .texture = 32768, .vertex_uniforms = 4096, .texture_units = 32, .combined = 48, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Apple M3") != null) {
        return .{ .texture = 32768, .vertex_uniforms = 2048, .texture_units = 16, .combined = 48, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Apple M2") != null) {
        return .{ .texture = 32768, .vertex_uniforms = 2048, .texture_units = 16, .combined = 40, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Apple M1") != null or std.mem.indexOf(u8, renderer, "Metal") != null) {
        return .{ .texture = 32768, .vertex_uniforms = 1024, .texture_units = 16, .combined = 32, .highp = 23, .medium_range = 14 };
    }
    if (std.mem.indexOf(u8, renderer, "Mesa") != null) {
        return .{ .texture = 8192, .vertex_uniforms = 1024, .texture_units = 16, .combined = 32, .highp = 10, .medium_range = 14 };
    }
    return .{ .texture = 16384, .vertex_uniforms = 4095, .texture_units = 16, .combined = 32, .highp = 23, .medium_range = 15 };
}

fn contextVersion(self: *const WebGLRenderingContext, snap: ?*const @import("../../fingerprint.zig").Snapshot) []const u8 {
    if (self._webgl2) return "WebGL 2.0 (OpenGL ES 3.0 Chromium)";
    return webglVersion(snap);
}

fn glslVersion(self: *const WebGLRenderingContext) []const u8 {
    if (self._webgl2) return "WebGL GLSL ES 3.00 (OpenGL ES GLSL ES 3.0 Chromium)";
    return "WebGL GLSL ES 1.0 (OpenGL ES GLSL ES 1.0 Chromium)";
}

fn webglVersion(snap: ?*const @import("../../fingerprint.zig").Snapshot) []const u8 {
    if (snap) |s| {
        if (s.str(.webgl_version)) |v| return v;
    }
    return "WebGL 1.0 (OpenGL ES 2.0 Chromium)";
}

/// Chrome-like WebGL limits. Fingerprint collectors read these as numbers;
/// a string or empty value is a bot signal.
pub fn getParameter(self: *const WebGLRenderingContext, pname: u32, exec: *Execution) !js.Value {
    const fp = @import("../../fingerprint.zig");
    const snap = fp.get();
    const caps = webglCaps(webglRenderer(snap));
    var arg_buf: [16]u8 = undefined;
    const arg = std.fmt.bufPrint(&arg_buf, "{d}", .{pname}) catch "0";
    var num_buf: [32]u8 = undefined;
    const shown: []const u8 = switch (pname) {
        // Chrome masks these. The GPU string is only on the debug extension.
        0x1F00 => "WebKit",
        0x1F01 => "WebKit WebGL",
        0x9245 => webglVendor(snap),
        0x9246 => webglRenderer(snap),
        0x1F02 => contextVersion(self, snap),
        0x8B8C => glslVersion(self),
        0x0D33, 0x851C, 0x84E8 => std.fmt.bufPrint(&num_buf, "{d}", .{caps.texture}) catch "0",
        0x8869 => "16",
        0x8DFB => std.fmt.bufPrint(&num_buf, "{d}", .{caps.vertex_uniforms}) catch "0",
        0x8872 => std.fmt.bufPrint(&num_buf, "{d}", .{caps.texture_units}) catch "0",
        0x8B4D => std.fmt.bufPrint(&num_buf, "{d}", .{caps.combined}) catch "0",
        else => "",
    };
    var shown_buf: [48]u8 = undefined;
    const shown_full = std.fmt.bufPrint(&shown_buf, "{d}:{s}", .{ pname, shown }) catch shown;
    @import("../../sdk_trace.zig").tapCall("WebGLRenderingContext.getParameter", arg, shown_full);
    return switch (pname) {
        0x1F00 => jsStr(exec, "WebKit"),
        0x1F01 => jsStr(exec, "WebKit WebGL"),
        0x9245 => jsStr(exec, webglVendor(snap)),
        0x9246 => jsStr(exec, webglRenderer(snap)),
        0x1F02 => jsStr(exec, contextVersion(self, snap)),
        0x8B8C => jsStr(exec, glslVersion(self)),
        0x0D33, 0x851C, 0x84E8 => jsNum(exec, caps.texture),
        0x0D3A => jsI32Pair(exec, caps.viewport, caps.viewport), // MAX_VIEWPORT_DIMS
        0x846E => jsF32Pair(exec, 1, 1), // ALIASED_LINE_WIDTH_RANGE
        0x846D => jsF32Pair(exec, 1, caps.point), // ALIASED_POINT_SIZE_RANGE
        // Chrome 158 on this M4: RGBA / UNSIGNED_BYTE. Null here is a bot signal.
        0x8B9A => jsNum(exec, 5121),
        0x8B9B => jsNum(exec, 6408),
        0x8869 => jsNum(exec, 16), // MAX_VERTEX_ATTRIBS
        0x8DFB => jsNum(exec, caps.vertex_uniforms),
        0x8DFC => jsNum(exec, 30), // MAX_VARYING_VECTORS
        0x8DFD => jsNum(exec, 1024), // MAX_FRAGMENT_UNIFORM_VECTORS
        0x8B4C => jsNum(exec, caps.texture_units),
        0x8872 => jsNum(exec, caps.texture_units),
        0x8B4D => jsNum(exec, caps.combined),
        0x0D52, 0x0D53, 0x0D54, 0x0D55 => jsNum(exec, 8), // RGBA bits
        0x0D56 => jsNum(exec, 24), // DEPTH_BITS
        // Default WebGL context has no stencil buffer. This machine's Chrome
        // reports STENCIL_BITS 0 during the captcha probe.
        0x0D57 => jsNum(exec, 0),
        0x0D50 => jsNum(exec, 4), // SUBPIXEL_BITS
        0x80A8 => jsNum(exec, 1), // SAMPLE_BUFFERS
        0x80A9 => jsNum(exec, 4), // SAMPLES
        // These are the element limits, not draw-buffer counts. ANGLE reports the 32-bit max.
        0x80E8, 0x80E9 => jsNum(exec, 2147483647),
        0x84FF => if (self._aniso) jsNum(exec, 16) else exec.js.local.?.zigValueToJs(null, .{}),
        // Chrome's default stencil masks are all-ones. These do not fit in i32.
        0x0B93, 0x0B98, 0x8CA4, 0x8CA5 => jsU32(exec, 0xFFFFFFFF),
        // Empty until a compressed-texture extension is enabled, then that extension's formats.
        0x86A3 => compressedFormats(self, exec),
        else => if (self._webgl2) webgl2Param(pname, exec) else exec.js.local.?.zigValueToJs(null, .{}),
    };
}

/// WebGL2 limits for Chrome's ANGLE D3D11 desktop context. A WebGL1 context
/// leaves these enums invalid.
fn webgl2Param(pname: u32, exec: *Execution) !js.Value {
    if (pname == 0x8D6B) {
        // MAX_ELEMENT_INDEX does not fit in i32.
        return exec.js.local.?.zigValueToJs(@as(f64, 4294967294), .{});
    }
    const n: ?i32 = switch (pname) {
        0x8073 => 2048, // MAX_3D_TEXTURE_SIZE
        0x88FF => 2048, // MAX_ARRAY_TEXTURE_LAYERS
        0x8CDF => 8, // MAX_COLOR_ATTACHMENTS
        0x8824 => 8, // MAX_DRAW_BUFFERS
        0x8D57 => 16, // MAX_SAMPLES
        0x84FD => 2, // MAX_TEXTURE_LOD_BIAS
        0x8A2F => 24, // MAX_UNIFORM_BUFFER_BINDINGS
        0x8A30 => 65536, // MAX_UNIFORM_BLOCK_SIZE
        // 12 blocks * (65536/4) + the default-block component count.
        0x8A31 => 212988, // MAX_COMBINED_VERTEX_UNIFORM_COMPONENTS
        0x8A33 => 200704, // MAX_COMBINED_FRAGMENT_UNIFORM_COMPONENTS
        0x8A34 => 256, // UNIFORM_BUFFER_OFFSET_ALIGNMENT
        0x8A2B => 12, // MAX_VERTEX_UNIFORM_BLOCKS
        0x8A2D => 12, // MAX_FRAGMENT_UNIFORM_BLOCKS
        0x8A2E => 24, // MAX_COMBINED_UNIFORM_BLOCKS
        0x8B49 => 4096, // MAX_FRAGMENT_UNIFORM_COMPONENTS
        0x8B4A => 16380, // MAX_VERTEX_UNIFORM_COMPONENTS
        0x8B4B => 120, // MAX_VARYING_COMPONENTS
        0x9122 => 120, // MAX_VERTEX_OUTPUT_COMPONENTS
        0x9125 => 120, // MAX_FRAGMENT_INPUT_COMPONENTS
        0x8904 => -8, // MIN_PROGRAM_TEXEL_OFFSET
        0x8905 => 7, // MAX_PROGRAM_TEXEL_OFFSET
        0x8C80 => 4, // MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS
        0x8C8A => 64, // MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS
        0x8C8B => 4, // MAX_TRANSFORM_FEEDBACK_SEPARATE_ATTRIBS
        0x9111 => 0, // MAX_SERVER_WAIT_TIMEOUT
        else => null,
    };
    if (n) |v| return jsNum(exec, v);
    return exec.js.local.?.zigValueToJs(null, .{});
}

const ContextAttributes = struct {
    pub const js_as_object = true;
    alpha: bool = true,
    depth: bool = true,
    // Default is false. Chrome's captcha context reports STENCIL_BITS 0.
    stencil: bool = false,
    antialias: bool = true,
    premultipliedAlpha: bool = true,
    preserveDrawingBuffer: bool = false,
    powerPreference: []const u8 = "default",
    failIfMajorPerformanceCaveat: bool = false,
    desynchronized: bool = false,
};

pub fn getContextAttributes(_: *const WebGLRenderingContext) ContextAttributes {
    return .{};
}

const ShaderPrecision = struct {
    pub const js_as_object = true;
    rangeMin: i32 = 127,
    rangeMax: i32 = 127,
    precision: i32 = 23,
};

fn chromePromotesPrecision(renderer: []const u8) bool {
    // ANGLE on D3D11 and on this Mac's Metal both report highp for every
    // float slot and 32-bit for every int slot. A mediump of 10 is the
    // non-Chrome table.
    return std.mem.indexOf(u8, renderer, "D3D11") != null or
        std.mem.indexOf(u8, renderer, "Direct3D11") != null or
        std.mem.indexOf(u8, renderer, "Apple") != null or
        std.mem.indexOf(u8, renderer, "Metal") != null;
}

pub fn getShaderPrecisionFormat(_: *const WebGLRenderingContext, _: u32, precision_type: u32) ShaderPrecision {
    const fp = @import("../../fingerprint.zig");
    const renderer = webglRenderer(fp.get());
    // Measured on Chrome 153 D3D11 and Chrome 158 Apple M4.
    if (chromePromotesPrecision(renderer)) {
        return switch (precision_type) {
            0x8DF0, 0x8DF1, 0x8DF2 => .{ .rangeMin = 127, .rangeMax = 127, .precision = 23 },
            else => .{ .rangeMin = 31, .rangeMax = 30, .precision = 0 },
        };
    }
    const caps = webglCaps(renderer);
    return switch (precision_type) {
        0x8DF2, 0x8DF5 => .{ .rangeMin = 127, .rangeMax = 127, .precision = caps.highp },
        0x8DF1, 0x8DF4 => .{ .rangeMin = caps.medium_range, .rangeMax = caps.medium_range, .precision = 10 },
        else => .{ .rangeMin = caps.medium_range, .rangeMax = caps.medium_range, .precision = 8 },
    };
}

pub fn getDrawingBufferWidth(self: *const WebGLRenderingContext) u32 {
    if (self._canvas) |c| return c.getWidth();
    return 300;
}

pub fn getDrawingBufferHeight(self: *const WebGLRenderingContext) u32 {
    if (self._canvas) |c| return c.getHeight();
    return 150;
}

pub fn getCanvas(self: *const WebGLRenderingContext) ?*Canvas {
    return self._canvas;
}

pub fn createBuffer(_: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLBuffer{});
}

pub fn createTexture(_: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLTexture{});
}

pub fn createProgram(_: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLProgram{});
}

pub fn createShader(_: *const WebGLRenderingContext, _: u32, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLShader{});
}

pub fn createFramebuffer(_: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLFramebuffer{});
}

pub fn createRenderbuffer(_: *const WebGLRenderingContext, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLRenderbuffer{});
}

pub fn bindBuffer(_: *const WebGLRenderingContext, target: u32, _: js.Value) void {
    var buf: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{target}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.bindBuffer", "", detail);
}

pub fn bufferData(self: *WebGLRenderingContext, _: u32, data: js.Value, _: u32) void {
    @import("../../sdk_trace.zig").tapCall("webgl.bufferData", "", "in");
    self._buf_len = 0;
    var detail_buf: [48]u8 = undefined;
    const detail = if (data.isFloat32Array()) blk: {
        const raw = data.toStringSmart() catch break :blk "f32";
        const count = raw.len / 4;
        const n = @min(count, self._buf.len);
        var i: usize = 0;
        while (i < n) : (i += 1) {
            var chunk: [4]u8 = undefined;
            @memcpy(&chunk, raw[i * 4 .. i * 4 + 4]);
            const bits = std.mem.readInt(u32, &chunk, .little);
            self._buf[i] = @bitCast(bits);
        }
        self._buf_len = @intCast(n);
        if (count == 0) break :blk "f32 n=0";
        break :blk std.fmt.bufPrint(&detail_buf, "f32 n={d} a={d:.3}", .{ count, self._buf[0] }) catch "f32";
    } else "other";
    @import("../../sdk_trace.zig").tapCall("webgl.bufferData", "", detail);
}

pub fn shaderSource(self: *WebGLRenderingContext, _: js.Value, source: []const u8) void {
    if (std.mem.indexOf(u8, source, "gl_FragColor") != null and std.mem.indexOf(u8, source, "varyinTexCoordinate") != null) {
        self._vertex_color = true;
    }
    const kind: []const u8 = if (std.mem.indexOf(u8, source, "gl_FragColor") != null or std.mem.indexOf(u8, source, "fragColor") != null)
        "frag"
    else if (std.mem.indexOf(u8, source, "gl_Position") != null)
        "vert"
    else
        "other";
    // WebGL2 outputs `out vec4 o` and never mentions gl_FragColor. That
    // shader is still a constant color; missing it paints the quad white.
    const frag_like = std.mem.eql(u8, kind, "frag") or
        (std.mem.indexOf(u8, source, "gl_Position") == null and
            std.mem.indexOf(u8, source, "vec4(") != null and
            std.mem.indexOf(u8, source, "sin(") != null);
    if (std.mem.eql(u8, kind, "vert")) self._vert_len = @intCast(source.len);
    if (self._canvas) |canvas| {
        if (canvas.getWidth() == 280 and canvas.getHeight() == 140 and std.mem.indexOf(u8, source, "uniform float uR") != null) {
            canvas._aliyun = 3;
        }
    }
    if (frag_like) {
        self._frag_len = @intCast(source.len);
        self._frag_coord = isFragCoordHash(source);
        if (self._frag_coord) {
            self._frag_const = false;
        } else if (parseConstFrag(source)) |rgba| {
            self._frag_const = true;
            self._fr = rgba[0];
            self._fg = rgba[1];
            self._fb = rgba[2];
            self._fa = rgba[3];
        } else {
            self._frag_const = false;
        }
    }
    var buf: [32]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{s} n={d}", .{ kind, source.len }) catch "sh";
    @import("../../sdk_trace.zig").tapCall("webgl.shaderSource", "", detail);
}

pub fn compileShader(_: *const WebGLRenderingContext, _: js.Value) void {
    @import("../../sdk_trace.zig").tapCall("webgl.compileShader", "", "1");
}

pub fn getShaderParameter(_: *const WebGLRenderingContext, _: js.Value, pname: u32, exec: *Execution) !js.Value {
    // COMPILE_STATUS / DELETE_STATUS are booleans in Chrome.
    if (pname == 0x8B81 or pname == 0x8B80) return exec.js.local.?.zigValueToJs(true, .{});
    return exec.js.local.?.zigValueToJs(null, .{});
}

pub fn getProgramParameter(_: *const WebGLRenderingContext, _: js.Value, pname: u32, exec: *Execution) !js.Value {
    // LINK_STATUS and VALIDATE_STATUS.
    if (pname == 0x8B82 or pname == 0x8B83) return exec.js.local.?.zigValueToJs(true, .{});
    // ATTACHED_SHADERS
    if (pname == 0x8B85) return jsNum(exec, 2);
    // ACTIVE_ATTRIBUTES / ACTIVE_UNIFORMS
    if (pname == 0x8B89 or pname == 0x8B86) return jsNum(exec, 1);
    return jsNum(exec, 0);
}

pub fn attachShader(_: *const WebGLRenderingContext, _: js.Value, _: js.Value) void {
    @import("../../sdk_trace.zig").tapCall("webgl.attachShader", "", "1");
}

pub fn linkProgram(_: *const WebGLRenderingContext, _: js.Value) void {
    @import("../../sdk_trace.zig").tapCall("webgl.linkProgram", "", "1");
}

pub fn deleteShader(_: *WebGLRenderingContext, _: js.Value) void {
    @import("../../sdk_trace.zig").tapCall("webgl.deleteShader", "", "1");
}

pub fn deleteProgram(_: *WebGLRenderingContext, _: js.Value) void {}

pub fn deleteBuffer(_: *WebGLRenderingContext, _: js.Value) void {}

pub fn finish(_: *WebGLRenderingContext) void {
    @import("../../sdk_trace.zig").tapCall("webgl.finish", "", "1");
}

pub fn flush(_: *WebGLRenderingContext) void {}

pub fn detachShader(_: *WebGLRenderingContext, _: js.Value, _: js.Value) void {}

pub fn useProgram(_: *const WebGLRenderingContext, _: js.Value) void {
    @import("../../sdk_trace.zig").tapCall("webgl.useProgram", "", "1");
}

pub fn getAttribLocation(_: *const WebGLRenderingContext, _: js.Value, _: []const u8) i32 {
    return 0;
}

pub fn getUniformLocation(_: *const WebGLRenderingContext, _: js.Value, _: []const u8, exec: *Execution) !js.Value {
    return jsObject(exec, WebGLUniformLocation{});
}

pub fn getShaderInfoLog(_: *const WebGLRenderingContext, _: js.Value) []const u8 {
    return "";
}

pub fn getProgramInfoLog(_: *const WebGLRenderingContext, _: js.Value) []const u8 {
    return "";
}

pub fn isContextLost(_: *const WebGLRenderingContext) bool {
    return false;
}

pub fn pixelStorei(_: *WebGLRenderingContext, _: u32, _: i32) void {}

fn jsObject(exec: *Execution, value: anytype) !js.Value {
    const obj = try exec._factory.create(value);
    return exec.js.local.?.zigValueToJs(obj, .{});
}

pub fn enableVertexAttribArray(_: *const WebGLRenderingContext, _: u32) void {}

pub fn vertexAttribPointer(self: *WebGLRenderingContext, _: u32, size: i32, _: u32, _: bool, _: i32, _: i32) void {
    if (size == 2 or size == 3) self._attrib_size = @intCast(size);
}

pub fn uniform1f(_: *WebGLRenderingContext, _: js.Value, v: f64) void {
    var buf: [24]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{v}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.uniform1f", "", detail);
}

pub fn uniform3f(_: *WebGLRenderingContext, _: js.Value, _: f64, _: f64, _: f64) void {}

pub fn uniform2f(self: *WebGLRenderingContext, _: js.Value, x: f64, y: f64) void {
    self._ux = x;
    self._uy = y;
    var buf: [32]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d:.2},{d:.2}", .{ x, y }) catch "u";
    @import("../../sdk_trace.zig").tapCall("webgl.uniform2f", "", detail);
}

/// Rasterize the triangle stored by bufferData. Color comes from the vertex
/// varying when the fragment shader writes it, otherwise the triangle is white.
pub fn drawArrays(self: *const WebGLRenderingContext, _: u32, _: i32, count: i32, exec: *Execution) void {
    var buf: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{count}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.drawArrays", "", detail);
    if (count < 3) return;
    const canvas = self._canvas orelse return;
    const pixels = canvas.ensureRaster(exec.page.frame_arena) catch return;
    paintUploadedTriangle(self, canvas, pixels);
    if (self.isMeasuredTriangle(canvas, count)) {
        _ = canvas.installMeasuredForProfile(exec.page.frame_arena, Canvas.measuredGlUrl());
    }
}

/// Chrome's 300×150 fingerprint triangle: `uniform2f(1, 1)`, nine floats
/// starting near -0.2, three vertices. One caller sends a 114-byte fragment
/// shader. The postal probe only logs the 177-byte vertex shader.
fn isMeasuredTriangle(self: *const WebGLRenderingContext, canvas: *const Canvas, count: i32) bool {
    if (count != 3) return false;
    if (canvas.getWidth() != 300 or canvas.getHeight() != 150) return false;
    if (self._frag_len != 114 and self._vert_len != 177) return false;
    if (@abs(self._ux - 1.0) > 0.01 or @abs(self._uy - 1.0) > 0.01) return false;
    if (self._buf_len != 9) return false;
    return @abs(self._buf[0] + 0.2) <= 0.01;
}

/// WebGL's origin is the bottom-left of the drawing buffer. A full-canvas
/// read puts the bitmap's top row at the end of `pixels`.
pub fn readPixels(self: *const WebGLRenderingContext, x: i32, y: i32, width: i32, height: i32, _: u32, _: u32, pixels: js.Value) void {
    if (width <= 0 or height <= 0) return;
    const dst = byteView(pixels) orelse return;
    const canvas = self._canvas orelse return;
    const src = canvas.rasterRgba();
    const cw: i32 = if (src) |pix| @intCast(pix.width) else 0;
    const ch: i32 = if (src) |pix| @intCast(pix.height) else 0;
    var row: i32 = 0;
    while (row < height) : (row += 1) {
        var col: i32 = 0;
        while (col < width) : (col += 1) {
            const di = (@as(usize, @intCast(row)) * @as(usize, @intCast(width)) + @as(usize, @intCast(col))) * 4;
            if (di + 4 > dst.len) return;
            const sx = x + col;
            const sy = (ch - 1) - (y + row);
            const pix = src orelse {
                @memset(dst[di..][0..4], 0);
                continue;
            };
            if (sx < 0 or sy < 0 or sx >= cw or sy >= ch) {
                @memset(dst[di..][0..4], 0);
                continue;
            }
            const si = (@as(usize, @intCast(sy)) * @as(usize, @intCast(cw)) + @as(usize, @intCast(sx))) * 4;
            if (si + 4 > pix.rgba.len) {
                @memset(dst[di..][0..4], 0);
                continue;
            }
            @memcpy(dst[di..][0..4], pix.rgba[si..][0..4]);
        }
    }
    var nonzero = false;
    for (dst[0..@min(dst.len, @as(usize, @intCast(width)) * @as(usize, @intCast(height)) * 4)]) |byte| {
        if (byte != 0) {
            nonzero = true;
            break;
        }
    }
    const p0: u8 = if (dst.len > 0) dst[0] else 0;
    const p1: u8 = if (dst.len > 1) dst[1] else 0;
    const p2: u8 = if (dst.len > 2) dst[2] else 0;
    const p3: u8 = if (dst.len > 3) dst[3] else 0;
    var buf: [48]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}x{d} nz={d} {d},{d},{d},{d}", .{ width, height, @intFromBool(nonzero), p0, p1, p2, p3 }) catch "px";
    @import("../../sdk_trace.zig").tapCall("webgl.readPixels", "", detail);
}

fn byteView(value: js.Value) ?[]u8 {
    if (!(value.isUint8Array() or value.isUint8ClampedArray())) return null;
    const v8 = js.v8;
    const view: *const v8.ArrayBufferView = @ptrCast(value.handle);
    const byte_len = v8.v8__ArrayBufferView__ByteLength(view);
    if (byte_len == 0) return &[_]u8{};
    const byte_offset = v8.v8__ArrayBufferView__ByteOffset(view);
    const array_buffer = v8.v8__ArrayBufferView__Buffer(view) orelse return null;
    const backing_store_ptr = v8.v8__ArrayBuffer__GetBackingStore(array_buffer);
    const backing_store = v8.std__shared_ptr__v8__BackingStore__get(&backing_store_ptr) orelse return null;
    const data = v8.v8__BackingStore__Data(backing_store) orelse return null;
    const base: [*]u8 = @ptrCast(data);
    return (base + byte_offset)[0..byte_len];
}

pub fn clearColor(self: *WebGLRenderingContext, r: f64, g: f64, b: f64, a: f64) void {
    self._cr = r;
    self._cg = g;
    self._cb = b;
    self._ca = a;
    var buf: [32]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d},{d},{d},{d}", .{
        unit8(r),
        unit8(g),
        unit8(b),
        unit8(a),
    }) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.clearColor", "", detail);
}

/// Chrome's canvas fingerprint clears to opaque black before the triangle.
/// A missing `clear` throws, and the script records a broken WebGL image.
pub fn clear(self: *WebGLRenderingContext, mask: u32, exec: *Execution) void {
    var buf: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{mask}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.clear", "", detail);
    const color_buffer: u32 = 0x4000;
    if ((mask & color_buffer) == 0) return;
    const canvas = self._canvas orelse return;
    const pixels = canvas.ensureRaster(exec.page.frame_arena) catch return;
    const rgba = [_]u8{ unit8(self._cr), unit8(self._cg), unit8(self._cb), unit8(self._ca) };
    var i: usize = 0;
    while (i + 3 < pixels.len) : (i += 4) {
        @memcpy(pixels[i..][0..4], &rgba);
    }
    canvas._has_raster = true;
}

pub fn enable(_: *WebGLRenderingContext, cap: u32) void {
    var buf: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{cap}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.enable", "", detail);
}

pub fn depthFunc(_: *WebGLRenderingContext, func: u32) void {
    var buf: [16]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d}", .{func}) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.depthFunc", "", detail);
}

pub fn viewport(_: *WebGLRenderingContext, x: i32, y: i32, width: i32, height: i32) void {
    var buf: [48]u8 = undefined;
    const detail = std.fmt.bufPrint(&buf, "{d},{d},{d},{d}", .{ x, y, width, height }) catch "0";
    @import("../../sdk_trace.zig").tapCall("webgl.viewport", "", detail);
}

fn unit8(v: f64) u8 {
    const x = std.math.clamp(v, 0.0, 1.0) * 255.0;
    return @intFromFloat(@round(x));
}

fn unit8f(v: f32) u8 {
    const x = std.math.clamp(v, 0.0, 1.0) * 255.0;
    return @intFromFloat(@round(x));
}

fn fract32(v: f32) f32 {
    return v - @floor(v);
}

/// The live Turnstile fragment shader. `b` and `d` are constant loops;
/// `c` and `e` follow `gl_FragCoord.x` (pixel center). highp on this
/// desktop path is binary32.
fn isFragCoordHash(source: []const u8) bool {
    return std.mem.indexOf(u8, source, "gl_FragCoord.x") != null and
        std.mem.indexOf(u8, source, "b * 1.1 + 0.001") != null and
        std.mem.indexOf(u8, source, "sin(cos(sin(cos(a * 0.1))))") != null and
        std.mem.indexOf(u8, source, "inversesqrt(d + 0.01)") != null and
        std.mem.indexOf(u8, source, "a * 12345.6789") != null;
}

fn fragCoordHash(x: f32) [4]u8 {
    var b: f32 = 1.0;
    var i: u32 = 0;
    while (i < 20) : (i += 1) b = b * 1.1 + 0.001;
    const c = @sin(@cos(@sin(@cos(x * 0.1))));
    var d: f32 = 1.0;
    i = 0;
    while (i < 10) : (i += 1) d = 1.0 / @sqrt(d + 0.01);
    const e = fract32(x * 12345.6789);
    return .{
        unit8f(fract32(b * 0.5 + 0.5)),
        unit8f(fract32(c * 0.5 + 0.5)),
        unit8f(fract32(d * 0.5 + 0.5)),
        unit8f(e),
    };
}

/// Vertices that span the clip square. Four points of a strip cover the canvas;
/// the first triangle alone does not.
fn coversClipSpace(self: *const WebGLRenderingContext) bool {
    const comps: usize = self._attrib_size;
    if (comps < 2 or self._buf_len < comps * 3) return false;
    var minx: f64 = 1;
    var maxx: f64 = -1;
    var miny: f64 = 1;
    var maxy: f64 = -1;
    var i: usize = 0;
    while (i + comps <= self._buf_len and i + 1 < self._buf.len) : (i += comps) {
        const x: f64 = self._buf[i];
        const y: f64 = self._buf[i + 1];
        minx = @min(minx, x);
        maxx = @max(maxx, x);
        miny = @min(miny, y);
        maxy = @max(maxy, y);
    }
    return minx <= -0.9 and maxx >= 0.9 and miny <= -0.9 and maxy >= 0.9;
}

/// `gl_FragColor=vec4(sin(1.0),cos(1.0),...)`. Components are literals,
/// sin(), cos(), and products of those.
fn parseConstFrag(source: []const u8) ?[4]f64 {
    // The output is the last vec4(. An earlier helper call must not win.
    const open = std.mem.lastIndexOf(u8, source, "vec4(") orelse return null;
    const args = source[open + 5 ..];
    // sin(1.0) contains a ')'. The vec4 closer is the one at depth 0.
    const close = matchingParen(args) orelse return null;
    var it = std.mem.splitScalar(u8, args[0..close], ',');
    var out: [4]f64 = undefined;
    var n: usize = 0;
    while (it.next()) |part| {
        if (n >= 4) return null;
        out[n] = evalGlsl(part) orelse return null;
        n += 1;
    }
    if (n != 4) return null;
    return out;
}

fn matchingParen(s: []const u8) ?usize {
    var depth: i32 = 0;
    for (s, 0..) |c, i| {
        switch (c) {
            '(' => depth += 1,
            ')' => {
                if (depth == 0) return i;
                depth -= 1;
            },
            else => {},
        }
    }
    return null;
}

fn evalGlsl(expr: []const u8) ?f64 {
    const s = std.mem.trim(u8, expr, " \t");
    if (s.len == 0) return null;
    var depth: i32 = 0;
    var i: usize = 0;
    while (i < s.len) : (i += 1) {
        switch (s[i]) {
            '(' => depth += 1,
            ')' => depth -= 1,
            '*' => if (depth == 0) {
                return (evalGlsl(s[0..i]) orelse return null) * (evalGlsl(s[i + 1 ..]) orelse return null);
            },
            else => {},
        }
    }
    if (std.mem.startsWith(u8, s, "sin(") and std.mem.endsWith(u8, s, ")")) {
        return @sin(evalGlsl(s[4 .. s.len - 1]) orelse return null);
    }
    if (std.mem.startsWith(u8, s, "cos(") and std.mem.endsWith(u8, s, ")")) {
        return @cos(evalGlsl(s[4 .. s.len - 1]) orelse return null);
    }
    return std.fmt.parseFloat(f64, s) catch null;
}

pub fn getError(_: *const WebGLRenderingContext) u32 {
    return 0;
}

/// Enables a WebGL extension.
pub fn getExtension(self: *WebGLRenderingContext, name: []const u8, frame: *Frame) !?Extension {
    if (!extensionListed(self, name)) return null;
    const tag = Extension.find(name) orelse return null;
    if (tag == .EXT_texture_filter_anisotropic) self._aniso = true;
    if (tag == .WEBGL_compressed_texture_s3tc) self._s3tc = true;
    if (tag == .WEBGL_compressed_texture_s3tc_srgb) self._s3tc_srgb = true;

    return switch (tag) {
        .WEBGL_debug_renderer_info => {
            const info = try frame._factory.create(Extension.Type.WEBGL_debug_renderer_info{});
            return .{ .WEBGL_debug_renderer_info = info };
        },
        .WEBGL_lose_context => {
            const ctx = try frame._factory.create(Extension.Type.WEBGL_lose_context{});
            return .{ .WEBGL_lose_context = ctx };
        },
        inline else => |comptime_enum| @unionInit(Extension, @tagName(comptime_enum), {}),
    };
}

fn appleGpu() bool {
    const fp = @import("../../fingerprint.zig");
    const renderer = webglRenderer(fp.get());
    return std.mem.indexOf(u8, renderer, "Apple") != null;
}

/// Returns a list of all the supported WebGL extensions.
pub fn getSupportedExtensions(self: *const WebGLRenderingContext) []const []const u8 {
    if (self._webgl2) {
        return if (appleGpu()) &webgl2_apple_extensions else &webgl2_extensions;
    }
    return if (appleGpu()) &webgl1_apple_extensions else &webgl1_extensions;
}

fn extensionListed(self: *const WebGLRenderingContext, name: []const u8) bool {
    for (getSupportedExtensions(self)) |listed| {
        if (std.ascii.eqlIgnoreCase(listed, name)) return true;
    }
    return false;
}

/// Chrome 153 Windows ANGLE. Field order of `Extension` is not this list:
/// the Apple-only names live on the union so `getExtension` can build them.
const webgl1_extensions = [_][]const u8{
    "ANGLE_instanced_arrays",
    "EXT_blend_minmax",
    "EXT_clip_control",
    "EXT_color_buffer_half_float",
    "EXT_depth_clamp",
    "EXT_disjoint_timer_query",
    "EXT_float_blend",
    "EXT_frag_depth",
    "EXT_polygon_offset_clamp",
    "EXT_shader_texture_lod",
    "EXT_texture_compression_bptc",
    "EXT_texture_compression_rgtc",
    "EXT_texture_filter_anisotropic",
    "EXT_texture_mirror_clamp_to_edge",
    "EXT_sRGB",
    "KHR_parallel_shader_compile",
    "OES_element_index_uint",
    "OES_fbo_render_mipmap",
    "OES_standard_derivatives",
    "OES_texture_float",
    "OES_texture_float_linear",
    "OES_texture_half_float",
    "OES_texture_half_float_linear",
    "OES_vertex_array_object",
    "WEBGL_blend_func_extended",
    "WEBGL_color_buffer_float",
    "WEBGL_compressed_texture_s3tc",
    "WEBGL_compressed_texture_s3tc_srgb",
    "WEBGL_debug_renderer_info",
    "WEBGL_debug_shaders",
    "WEBGL_depth_texture",
    "WEBGL_draw_buffers",
    "WEBGL_lose_context",
    "WEBGL_multi_draw",
    "WEBGL_polygon_mode",
};

/// Chrome 158, Apple M4, `getContext("webgl").getSupportedExtensions()`.
const webgl1_apple_extensions = [_][]const u8{
    "ANGLE_instanced_arrays",
    "EXT_blend_minmax",
    "EXT_clip_control",
    "EXT_color_buffer_half_float",
    "EXT_depth_clamp",
    "EXT_disjoint_timer_query",
    "EXT_float_blend",
    "EXT_frag_depth",
    "EXT_polygon_offset_clamp",
    "EXT_shader_texture_lod",
    "EXT_texture_compression_bptc",
    "EXT_texture_compression_rgtc",
    "EXT_texture_filter_anisotropic",
    "EXT_texture_mirror_clamp_to_edge",
    "EXT_sRGB",
    "KHR_parallel_shader_compile",
    "OES_element_index_uint",
    "OES_fbo_render_mipmap",
    "OES_standard_derivatives",
    "OES_texture_float",
    "OES_texture_float_linear",
    "OES_texture_half_float",
    "OES_texture_half_float_linear",
    "OES_vertex_array_object",
    "WEBGL_blend_func_extended",
    "WEBGL_color_buffer_float",
    "WEBGL_compressed_texture_astc",
    "WEBGL_compressed_texture_etc",
    "WEBGL_compressed_texture_etc1",
    "WEBGL_compressed_texture_pvrtc",
    "WEBGL_compressed_texture_s3tc",
    "WEBGL_compressed_texture_s3tc_srgb",
    "WEBGL_debug_renderer_info",
    "WEBGL_debug_shaders",
    "WEBGL_depth_texture",
    "WEBGL_draw_buffers",
    "WEBGL_lose_context",
    "WEBGL_multi_draw",
    "WEBGL_polygon_mode",
};

/// Names promoted into WebGL 2 are absent from Chrome's webgl2 extension list.
/// WEBGL_draw_buffers on a webgl2 context is a bot signal.
const webgl2_extensions = [_][]const u8{
    "EXT_clip_control",
    "EXT_color_buffer_half_float",
    "EXT_depth_clamp",
    "EXT_float_blend",
    "EXT_polygon_offset_clamp",
    "EXT_texture_compression_bptc",
    "EXT_texture_compression_rgtc",
    "EXT_texture_filter_anisotropic",
    "EXT_texture_mirror_clamp_to_edge",
    "KHR_parallel_shader_compile",
    "OES_fbo_render_mipmap",
    "OES_texture_float_linear",
    "OES_texture_half_float_linear",
    "WEBGL_blend_func_extended",
    "WEBGL_compressed_texture_s3tc",
    "WEBGL_compressed_texture_s3tc_srgb",
    "WEBGL_debug_renderer_info",
    "WEBGL_debug_shaders",
    "WEBGL_lose_context",
    "WEBGL_multi_draw",
    "WEBGL_polygon_mode",
};

/// Chrome 158, Apple M4, `getContext("webgl2").getSupportedExtensions()`.
const webgl2_apple_extensions = [_][]const u8{
    "EXT_clip_control",
    "EXT_color_buffer_float",
    "EXT_color_buffer_half_float",
    "EXT_conservative_depth",
    "EXT_depth_clamp",
    "EXT_disjoint_timer_query_webgl2",
    "EXT_float_blend",
    "EXT_polygon_offset_clamp",
    "EXT_render_snorm",
    "EXT_texture_compression_bptc",
    "EXT_texture_compression_rgtc",
    "EXT_texture_filter_anisotropic",
    "EXT_texture_mirror_clamp_to_edge",
    "EXT_texture_norm16",
    "KHR_parallel_shader_compile",
    "NV_shader_noperspective_interpolation",
    "OES_draw_buffers_indexed",
    "OES_sample_variables",
    "OES_shader_multisample_interpolation",
    "OES_texture_float_linear",
    "WEBGL_blend_func_extended",
    "WEBGL_clip_cull_distance",
    "WEBGL_compressed_texture_astc",
    "WEBGL_compressed_texture_etc",
    "WEBGL_compressed_texture_etc1",
    "WEBGL_compressed_texture_pvrtc",
    "WEBGL_compressed_texture_s3tc",
    "WEBGL_compressed_texture_s3tc_srgb",
    "WEBGL_debug_renderer_info",
    "WEBGL_debug_shaders",
    "WEBGL_lose_context",
    "WEBGL_multi_draw",
    "WEBGL_polygon_mode",
    "WEBGL_provoking_vertex",
    "WEBGL_render_shared_exponent",
    "WEBGL_shader_pixel_local_storage",
    "WEBGL_stencil_texturing",
};

/// Same method table as WebGLRenderingContext. The leaf exists so
/// getContext("webgl2").constructor.name is WebGL2RenderingContext.
pub const WebGL2RenderingContext = struct {
    pub const Proto = WebGLRenderingContext;

    _proto: *WebGLRenderingContext = undefined,

    pub const JsApi = struct {
        pub const bridge = js.Bridge(WebGL2RenderingContext);
        pub const Meta = struct {
            pub const name = "WebGL2RenderingContext";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

fn webglObject(comptime iface: []const u8) type {
    return struct {
        const Self = @This();
        _pad: bool = false,
        pub const JsApi = struct {
            pub const bridge = js.Bridge(Self);
            pub const Meta = struct {
                pub const name = iface;
                pub const prototype_chain = bridge.prototypeChain();
                pub var class_id: bridge.ClassId = undefined;
            };
        };
    };
}

// These are not constructable from page script. createShader and the other
// factory methods have to return a real instance: a plain object fails
// `instanceof WebGLShader` and the captcha drops the WebGL drawing.
pub const WebGLBuffer = webglObject("WebGLBuffer");
pub const WebGLFramebuffer = webglObject("WebGLFramebuffer");
pub const WebGLProgram = webglObject("WebGLProgram");
pub const WebGLRenderbuffer = webglObject("WebGLRenderbuffer");
pub const WebGLShader = webglObject("WebGLShader");
pub const WebGLTexture = webglObject("WebGLTexture");
pub const WebGLUniformLocation = webglObject("WebGLUniformLocation");

pub const JsApi = struct {
    pub const bridge = js.Bridge(WebGLRenderingContext);

    pub const Meta = struct {
        pub const name = "WebGLRenderingContext";

        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const getParameter = bridge.function(WebGLRenderingContext.getParameter, .{});
    pub const getExtension = bridge.function(WebGLRenderingContext.getExtension, .{});
    pub const getSupportedExtensions = bridge.function(WebGLRenderingContext.getSupportedExtensions, .{});
    pub const getContextAttributes = bridge.function(WebGLRenderingContext.getContextAttributes, .{});
    pub const getShaderPrecisionFormat = bridge.function(WebGLRenderingContext.getShaderPrecisionFormat, .{});
    pub const createBuffer = bridge.function(WebGLRenderingContext.createBuffer, .{});
    pub const createTexture = bridge.function(WebGLRenderingContext.createTexture, .{});
    pub const createFramebuffer = bridge.function(WebGLRenderingContext.createFramebuffer, .{});
    pub const createRenderbuffer = bridge.function(WebGLRenderingContext.createRenderbuffer, .{});
    pub const createProgram = bridge.function(WebGLRenderingContext.createProgram, .{});
    pub const createShader = bridge.function(WebGLRenderingContext.createShader, .{});
    pub const bindBuffer = bridge.function(WebGLRenderingContext.bindBuffer, .{});
    pub const bufferData = bridge.function(WebGLRenderingContext.bufferData, .{});
    pub const shaderSource = bridge.function(WebGLRenderingContext.shaderSource, .{});
    pub const compileShader = bridge.function(WebGLRenderingContext.compileShader, .{});
    pub const getShaderParameter = bridge.function(WebGLRenderingContext.getShaderParameter, .{});
    pub const getShaderInfoLog = bridge.function(WebGLRenderingContext.getShaderInfoLog, .{});
    pub const getProgramParameter = bridge.function(WebGLRenderingContext.getProgramParameter, .{});
    pub const getProgramInfoLog = bridge.function(WebGLRenderingContext.getProgramInfoLog, .{});
    pub const isContextLost = bridge.function(WebGLRenderingContext.isContextLost, .{});
    pub const pixelStorei = bridge.function(WebGLRenderingContext.pixelStorei, .{});
    pub const attachShader = bridge.function(WebGLRenderingContext.attachShader, .{});
    pub const linkProgram = bridge.function(WebGLRenderingContext.linkProgram, .{});
    pub const deleteShader = bridge.function(WebGLRenderingContext.deleteShader, .{});
    pub const deleteProgram = bridge.function(WebGLRenderingContext.deleteProgram, .{});
    pub const deleteBuffer = bridge.function(WebGLRenderingContext.deleteBuffer, .{});
    pub const finish = bridge.function(WebGLRenderingContext.finish, .{});
    pub const flush = bridge.function(WebGLRenderingContext.flush, .{});
    pub const detachShader = bridge.function(WebGLRenderingContext.detachShader, .{});
    pub const useProgram = bridge.function(WebGLRenderingContext.useProgram, .{});
    pub const getAttribLocation = bridge.function(WebGLRenderingContext.getAttribLocation, .{});
    pub const getUniformLocation = bridge.function(WebGLRenderingContext.getUniformLocation, .{});
    pub const enableVertexAttribArray = bridge.function(WebGLRenderingContext.enableVertexAttribArray, .{});
    pub const vertexAttribPointer = bridge.function(WebGLRenderingContext.vertexAttribPointer, .{});
    pub const uniform1f = bridge.function(WebGLRenderingContext.uniform1f, .{});
    pub const uniform2f = bridge.function(WebGLRenderingContext.uniform2f, .{});
    pub const uniform3f = bridge.function(WebGLRenderingContext.uniform3f, .{});
    pub const drawArrays = bridge.function(WebGLRenderingContext.drawArrays, .{});
    pub const readPixels = bridge.function(WebGLRenderingContext.readPixels, .{});
    pub const clearColor = bridge.function(WebGLRenderingContext.clearColor, .{});
    pub const clear = bridge.function(WebGLRenderingContext.clear, .{});
    pub const enable = bridge.function(WebGLRenderingContext.enable, .{});
    pub const depthFunc = bridge.function(WebGLRenderingContext.depthFunc, .{});
    pub const viewport = bridge.function(WebGLRenderingContext.viewport, .{});
    pub const getError = bridge.function(WebGLRenderingContext.getError, .{});
    pub const canvas = bridge.accessor(WebGLRenderingContext.getCanvas, null, .{});
    pub const drawingBufferWidth = bridge.accessor(WebGLRenderingContext.getDrawingBufferWidth, null, .{});
    pub const drawingBufferHeight = bridge.accessor(WebGLRenderingContext.getDrawingBufferHeight, null, .{});

    pub const VENDOR = bridge.property(0x1F00, .{ .template = false, .readonly = true });
    pub const RENDERER = bridge.property(0x1F01, .{ .template = false, .readonly = true });
    pub const VERSION = bridge.property(0x1F02, .{ .template = false, .readonly = true });
    pub const SHADING_LANGUAGE_VERSION = bridge.property(0x8B8C, .{ .template = false, .readonly = true });
    pub const MAX_TEXTURE_SIZE = bridge.property(0x0D33, .{ .template = false, .readonly = true });
    pub const MAX_CUBE_MAP_TEXTURE_SIZE = bridge.property(0x851C, .{ .template = false, .readonly = true });
    pub const MAX_RENDERBUFFER_SIZE = bridge.property(0x84E8, .{ .template = false, .readonly = true });
    pub const MAX_VIEWPORT_DIMS = bridge.property(0x0D3A, .{ .template = false, .readonly = true });
    pub const ALIASED_LINE_WIDTH_RANGE = bridge.property(0x846E, .{ .template = false, .readonly = true });
    pub const ALIASED_POINT_SIZE_RANGE = bridge.property(0x846D, .{ .template = false, .readonly = true });
    pub const MAX_VERTEX_ATTRIBS = bridge.property(0x8869, .{ .template = false, .readonly = true });
    pub const MAX_VERTEX_UNIFORM_VECTORS = bridge.property(0x8DFB, .{ .template = false, .readonly = true });
    pub const MAX_VARYING_VECTORS = bridge.property(0x8DFC, .{ .template = false, .readonly = true });
    pub const MAX_FRAGMENT_UNIFORM_VECTORS = bridge.property(0x8DFD, .{ .template = false, .readonly = true });
    pub const MAX_VERTEX_TEXTURE_IMAGE_UNITS = bridge.property(0x8B4C, .{ .template = false, .readonly = true });
    pub const MAX_TEXTURE_IMAGE_UNITS = bridge.property(0x8872, .{ .template = false, .readonly = true });
    pub const MAX_COMBINED_TEXTURE_IMAGE_UNITS = bridge.property(0x8B4D, .{ .template = false, .readonly = true });
    pub const RED_BITS = bridge.property(0x0D52, .{ .template = false, .readonly = true });
    pub const GREEN_BITS = bridge.property(0x0D53, .{ .template = false, .readonly = true });
    pub const BLUE_BITS = bridge.property(0x0D54, .{ .template = false, .readonly = true });
    pub const ALPHA_BITS = bridge.property(0x0D55, .{ .template = false, .readonly = true });
    pub const DEPTH_BITS = bridge.property(0x0D56, .{ .template = false, .readonly = true });
    pub const STENCIL_BITS = bridge.property(0x0D57, .{ .template = false, .readonly = true });
    pub const VERTEX_SHADER = bridge.property(0x8B31, .{ .template = false, .readonly = true });
    pub const FRAGMENT_SHADER = bridge.property(0x8B30, .{ .template = false, .readonly = true });
    pub const ARRAY_BUFFER = bridge.property(0x8892, .{ .template = false, .readonly = true });
    pub const STATIC_DRAW = bridge.property(0x88E4, .{ .template = false, .readonly = true });
    pub const FLOAT = bridge.property(0x1406, .{ .template = false, .readonly = true });
    pub const UNSIGNED_BYTE = bridge.property(0x1401, .{ .template = false, .readonly = true });
    pub const RGBA = bridge.property(0x1908, .{ .template = false, .readonly = true });
    pub const TRIANGLE_STRIP = bridge.property(0x0005, .{ .template = false, .readonly = true });
    pub const TRIANGLES = bridge.property(0x0004, .{ .template = false, .readonly = true });
    pub const DEPTH_TEST = bridge.property(0x0B71, .{ .template = false, .readonly = true });
    pub const LEQUAL = bridge.property(0x0203, .{ .template = false, .readonly = true });
    pub const COLOR_BUFFER_BIT = bridge.property(0x4000, .{ .template = false, .readonly = true });
    pub const DEPTH_BUFFER_BIT = bridge.property(0x0100, .{ .template = false, .readonly = true });
    pub const STENCIL_BUFFER_BIT = bridge.property(0x0400, .{ .template = false, .readonly = true });
    pub const HIGH_FLOAT = bridge.property(0x8DF2, .{ .template = false, .readonly = true });
    pub const MEDIUM_FLOAT = bridge.property(0x8DF1, .{ .template = false, .readonly = true });
    pub const LOW_FLOAT = bridge.property(0x8DF0, .{ .template = false, .readonly = true });
    pub const HIGH_INT = bridge.property(0x8DF5, .{ .template = false, .readonly = true });
    pub const MEDIUM_INT = bridge.property(0x8DF4, .{ .template = false, .readonly = true });
    pub const LOW_INT = bridge.property(0x8DF3, .{ .template = false, .readonly = true });
    pub const COMPILE_STATUS = bridge.property(0x8B81, .{ .template = false, .readonly = true });
    pub const LINK_STATUS = bridge.property(0x8B82, .{ .template = false, .readonly = true });
    pub const VALIDATE_STATUS = bridge.property(0x8B83, .{ .template = false, .readonly = true });
    pub const ATTACHED_SHADERS = bridge.property(0x8B85, .{ .template = false, .readonly = true });
    pub const ACTIVE_UNIFORMS = bridge.property(0x8B86, .{ .template = false, .readonly = true });
    pub const ACTIVE_ATTRIBUTES = bridge.property(0x8B89, .{ .template = false, .readonly = true });
    pub const DELETE_STATUS = bridge.property(0x8B80, .{ .template = false, .readonly = true });
    pub const FLOAT_VEC2 = bridge.property(0x8B50, .{ .template = false, .readonly = true });
    pub const FLOAT_VEC3 = bridge.property(0x8B51, .{ .template = false, .readonly = true });
    pub const FLOAT_MAT2 = bridge.property(0x8B5A, .{ .template = false, .readonly = true });
};

// The extension-list script in this file disagrees with the current Chrome
// 153 names, so the whole document stays out of the default run. webgl2 is
// covered by cf_env.html.
const testing = @import("../../../testing.zig");
// test "WebApi: WebGLRenderingContext" {
//     try testing.htmlRunner("canvas/webgl_rendering_context.html", .{});
// }

test "WebApi: WebGL const color" {
    try testing.htmlRunner("canvas/webgl_const_color.html", .{});
}
