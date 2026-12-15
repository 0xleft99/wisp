//! Outline fonts are only parsed on the first Canvas text operation.
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder};

struct Pen {
    path: PathBuilder,
    offset: f32,
}
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(x + self.offset, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(x + self.offset, -y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.quad_to(a + self.offset, -b, x + self.offset, -y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path.cubic_to(
            a + self.offset,
            -b,
            c + self.offset,
            -d,
            x + self.offset,
            -y,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}

#[repr(C)]
pub struct Options {
    transform: [f64; 6],
    x: f64,
    y: f64,
    font_size: f64,
    max_width: f64,
    line_width: f64,
    width: u32,
    height: u32,
    color: [u8; 4],
    align: u8,
    baseline: u8,
}

fn font() -> Option<&'static Face<'static>> {
    static FACE: std::sync::OnceLock<Option<Face<'static>>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| Face::parse(include_bytes!("fonts/DejaVuSans.ttf"), 0).ok())
        .as_ref()
}

/// Both pointer arguments borrow the caller's memory. No font is loaded from disk.
#[no_mangle]
pub unsafe extern "C" fn lp_canvas_text(
    opts: &Options,
    ptr: *const u8,
    len: usize,
    dst: *mut u8,
) -> bool {
    if ptr.is_null()
        || dst.is_null()
        || len > 65536
        || opts.width == 0
        || opts.height == 0
        || (opts.width as u64) * (opts.height as u64) > 16_777_216
    {
        return false;
    }
    let Some(face) = font() else { return false };
    let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)) else {
        return false;
    };
    if !opts.font_size.is_finite() || opts.font_size <= 0. || opts.max_width <= 0. {
        return false;
    }
    let mut pen = Pen {
        path: PathBuilder::new(),
        offset: 0.,
    };
    for ch in text.chars().take(4096) {
        let Some(glyph) = face
            .glyph_index(ch)
            .or_else(|| face.glyph_index('\u{fffd}'))
        else {
            continue;
        };
        face.outline_glyph(glyph, &mut pen);
        pen.offset += face.glyph_hor_advance(glyph).unwrap_or_default() as f32;
    }
    let Some(path) = pen.path.finish() else {
        return true;
    };
    let sy = opts.font_size as f32 / face.units_per_em() as f32;
    let sx = sy.min(opts.max_width as f32 / pen.offset.max(1.));
    let x = opts.x as f32
        - sx * pen.offset
            * match opts.align {
                1 => 0.5,
                2 => 1.,
                _ => 0.,
            };
    let y = opts.y as f32
        + sy * match opts.baseline {
            1 => face.ascender() as f32,
            2 => (face.ascender() as f32 + face.descender() as f32) / 2.,
            3 => face.descender() as f32,
            _ => 0.,
        };
    let [a, b, c, d, e, f] = opts.transform.map(|v| v as f32);
    let t = Transform::from_row(
        a * sx,
        b * sx,
        c * sy,
        d * sy,
        a * x + c * y + e,
        b * x + d * y + f,
    );
    let Some(mut layer) = Pixmap::new(opts.width, opts.height) else {
        return false;
    };
    let mut paint = Paint::default();
    let [r, g, b, a] = opts.color;
    paint.set_color_rgba8(r, g, b, a);
    if opts.line_width > 0. {
        let stroke = Stroke {
            width: opts.line_width as f32 / sy,
            ..Default::default()
        };
        layer.stroke_path(&path, &paint, &stroke, t, None);
    } else {
        layer.fill_path(&path, &paint, FillRule::Winding, t, None);
    }
    super::composite_premul(
        std::slice::from_raw_parts_mut(dst, layer.data().len()),
        layer.data(),
    );
    true
}

/// Advance and ink bounds in the same face and units used for rasterization.
#[no_mangle]
pub unsafe extern "C" fn lp_canvas_metrics(
    ptr: *const u8,
    len: usize,
    size: f64,
    out: &mut [f64; 7],
) -> bool {
    if ptr.is_null() || len > 1048576 || !size.is_finite() || size <= 0.0 {
        return false;
    }
    let Some(face) = font() else { return false };
    let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)) else {
        return false;
    };
    let mut advance = 0.0;
    let mut bounds: Option<[f64; 4]> = None;
    for ch in text.chars() {
        let Some(glyph) = face
            .glyph_index(ch)
            .or_else(|| face.glyph_index('\u{fffd}'))
        else {
            continue;
        };
        if let Some(b) = face.glyph_bounding_box(glyph) {
            let x0 = advance + f64::from(b.x_min);
            let x1 = advance + f64::from(b.x_max);
            let y0 = f64::from(b.y_min);
            let y1 = f64::from(b.y_max);
            bounds = Some(match bounds {
                Some([l, r, b, t]) => [l.min(x0), r.max(x1), b.min(y0), t.max(y1)],
                None => [x0, x1, y0, y1],
            });
        }
        advance += f64::from(face.glyph_hor_advance(glyph).unwrap_or_default());
    }
    let [left, right, bottom, top] = bounds.unwrap_or_default();
    let scale = size / f64::from(face.units_per_em());
    *out = [
        advance,
        -left,
        right,
        top,
        -bottom,
        f64::from(face.ascender()),
        -f64::from(face.descender()),
    ]
    .map(|x| x * scale);
    true
}
