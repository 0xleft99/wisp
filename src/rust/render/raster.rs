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


// Lightweight raster operations are also needed for DOM images and Canvas.
// Document export is a separate optional font/layout pipeline.
#[cfg(feature = "document")]
#[path = "lib.rs"]
mod document;
#[cfg(feature = "document")]
pub use document::*;

mod glyphs;

use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// One canvas path verb in device pixels. `kind`: 0 move, 1 line, 2 quad,
/// 3 cubic, 4 close.
#[repr(C)]
pub struct LpPathVerb {
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub c1x: f32,
    pub c1y: f32,
    pub c2x: f32,
    pub c2y: f32,
}

/// Fills or strokes a path onto a straight-alpha RGBA buffer. The buffer is
/// the canvas bitmap the page already owns.
#[no_mangle]
pub unsafe extern "C" fn lp_canvas_paint(
    ops: *const LpPathVerb,
    ops_len: usize,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    stroke: u8,
    line_width: f32,
    evenodd: u8,
    width: u32,
    height: u32,
    pixels: *mut u8,
) -> i32 {
    if ops_len == 0 || width == 0 || height == 0 || pixels.is_null() {
        return 0;
    }
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        canvas_paint(ops, ops_len, r, g, b, a, stroke != 0, line_width, evenodd != 0, width, height, pixels)
    }));
    match caught {
        Ok(ok) => {
            if ok {
                0
            } else {
                -1
            }
        }
        Err(_) => -1,
    }
}

unsafe fn canvas_paint(
    ops: *const LpPathVerb,
    ops_len: usize,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    stroke: bool,
    line_width: f32,
    evenodd: bool,
    width: u32,
    height: u32,
    pixels: *mut u8,
) -> bool {
    let verbs = std::slice::from_raw_parts(ops, ops_len);
    let mut pb = PathBuilder::new();
    // Canvas fill closes each subpath. An arc is an open polyline unless the
    // page called closePath, and an unclosed circle paints nothing.
    let mut open = false;
    for v in verbs {
        match v.kind {
            0 => {
                if !stroke && open {
                    pb.close();
                }
                pb.move_to(v.x, v.y);
                open = true;
            }
            1 => {
                pb.line_to(v.x, v.y);
                open = true;
            }
            2 => {
                pb.quad_to(v.c1x, v.c1y, v.x, v.y);
                open = true;
            }
            3 => {
                pb.cubic_to(v.c1x, v.c1y, v.c2x, v.c2y, v.x, v.y);
                open = true;
            }
            4 => {
                pb.close();
                open = false;
            }
            _ => {}
        }
    }
    if !stroke && open {
        pb.close();
    }
    let Some(path) = pb.finish() else {
        return false;
    };
    let Some(mut layer) = Pixmap::new(width, height) else {
        return false;
    };
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(r, g, b, a);
    let rule = if evenodd {
        FillRule::EvenOdd
    } else {
        FillRule::Winding
    };
    if stroke {
        if !(line_width > 0.0) {
            return true;
        }
        let stroke = Stroke {
            width: line_width,
            miter_limit: 10.0,
            line_cap: LineCap::Butt,
            line_join: tiny_skia::LineJoin::Miter,
            dash: None,
        };
        layer.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    } else {
        layer.fill_path(&path, &paint, rule, Transform::identity(), None);
    }
    let n = (width as usize) * (height as usize) * 4;
    let dst = std::slice::from_raw_parts_mut(pixels, n);
    composite_premul(dst, layer.data());
    true
}

/// `src` is tiny-skia's premultiplied RGBA. `dst` is straight RGBA.
fn composite_premul(dst: &mut [u8], src: &[u8]) {
    let n = dst.len().min(src.len()) / 4;
    for i in 0..n {
        let o = i * 4;
        let sa = src[o + 3] as u32;
        if sa == 0 {
            continue;
        }
        let sr = src[o] as u32 * 255 / sa;
        let sg = src[o + 1] as u32 * 255 / sa;
        let sb = src[o + 2] as u32 * 255 / sa;
        let da = dst[o + 3] as u32;
        let out_a = sa + (da * (255 - sa)) / 255;
        if out_a == 0 {
            continue;
        }
        for (c, s) in [(0, sr), (1, sg), (2, sb)] {
            let d = dst[o + c] as u32;
            dst[o + c] = ((s * sa + d * da / 255 * (255 - sa)) / out_a).min(255) as u8;
        }
        dst[o + 3] = out_a.min(255) as u8;
    }
}

/// Decoded RGBA8 bitmap. `ptr` is a Rust `Vec` — free with `lp_image_rgba_free`.
#[repr(C)]
pub struct LpRgba {
    pub ptr: *mut u8,
    pub len: usize,
    pub width: u32,
    pub height: u32,
}

const MAX_DECODE_EDGE: u32 = 4096;

/// Decode PNG/JPEG/GIF/WebP/BMP into RGBA8. 0 on success.
#[no_mangle]
pub unsafe extern "C" fn lp_image_decode(
    ptr: *const u8,
    len: usize,
    out: *mut LpRgba,
) -> i32 {
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if ptr.is_null() || out.is_null() || len == 0 {
            return -1;
        }
        let bytes = std::slice::from_raw_parts(ptr, len);
        let reader = match image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()
        {
            Ok(r) => r,
            Err(_) => return -2,
        };
        let img = match reader.decode() {
            Ok(v) => v,
            Err(_) => return -2,
        };
        let rgba = img.to_rgba8();
        let width = rgba.width();
        let height = rgba.height();
        if width == 0 || height == 0 || width > MAX_DECODE_EDGE || height > MAX_DECODE_EDGE {
            return -3;
        }
        let mut raw = rgba.into_raw();
        let leaked = LpRgba {
            ptr: raw.as_mut_ptr(),
            len: raw.len(),
            width,
            height,
        };
        std::mem::forget(raw);
        *out = leaked;
        0
    }));
    match caught {
        Ok(rc) => rc,
        Err(_) => -4,
    }
}

#[no_mangle]
pub unsafe extern "C" fn lp_image_rgba_free(img: LpRgba) {
    if img.ptr.is_null() || img.len == 0 {
        return;
    }
    drop(Vec::from_raw_parts(img.ptr, img.len, img.len));
}
