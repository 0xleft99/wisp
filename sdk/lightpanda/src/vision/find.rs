//! Find a small picture inside a larger one.
//!
//! The sample may include a flat border. That border is left out, then the
//! remaining patch is matched with scale and rotation. The score uses both the
//! brightness pattern and the patch color, so a flat sky or a shoreline does
//! not win on brightness alone. Character clicks stay on the glyph reader.

/// Where the sample sits in the scene.
#[derive(Clone, Copy, Debug)]
pub struct PatchHit {
    /// Center, in scene pixels.
    pub x: f64,
    /// Center, in scene pixels.
    pub y: f64,
    pub w: u32,
    pub h: u32,
    /// Higher is a closer match. Color disagreement pulls this down.
    pub score: f64,
}

/// Locate `sample` inside `scene`.
///
/// Both arguments are encoded pictures (PNG, JPEG, or WebP).
pub fn find_patch(scene: &[u8], sample: &[u8]) -> Option<PatchHit> {
    let scene = image::load_from_memory(scene).ok()?.to_rgba8();
    let sample = image::load_from_memory(sample).ok()?.to_rgba8();
    let (sw, sh) = scene.dimensions();
    let (pw, ph) = sample.dimensions();
    if sw < 16 || sh < 16 || pw < 8 || ph < 8 {
        return None;
    }
    let canvas = canvas_of(&scene);
    let patch = foreground(&sample)?;
    if patch.w < 6 || patch.h < 6 {
        return None;
    }
    let mut best: Option<Hit> = None;
    for angle in (-160..=180).step_by(20) {
        for scale_i in 0..8 {
            let scale = 0.6 + scale_i as f64 * 0.25;
            let Some(view) = warp(&patch, scale, angle as f64) else {
                continue;
            };
            if view.w + 2 >= sw || view.h + 2 >= sh || view.n < 12 {
                continue;
            }
            consider(&canvas, &view, 2, angle as f64, scale, &mut best);
        }
    }
    let coarse = best?;
    if coarse.score < 0.30 {
        return None;
    }
    let mut best = Some(coarse);
    for angle in (coarse.angle as i32 - 10..=coarse.angle as i32 + 10).step_by(5) {
        for scale_i in -2..=2 {
            let scale = coarse.scale + scale_i as f64 * 0.08;
            if scale < 0.4 {
                continue;
            }
            let Some(view) = warp(&patch, scale, angle as f64) else {
                continue;
            };
            if view.w + 2 >= sw || view.h + 2 >= sh || view.n < 12 {
                continue;
            }
            let x0 = coarse.x.saturating_sub(8);
            let y0 = coarse.y.saturating_sub(8);
            let x1 = (coarse.x + view.w + 8).min(sw.saturating_sub(view.w));
            let y1 = (coarse.y + view.h + 8).min(sh.saturating_sub(view.h));
            consider_window(
                &canvas,
                &view,
                x0,
                y0,
                x1,
                y1,
                1,
                angle as f64,
                scale,
                &mut best,
            );
        }
    }
    let hit = best?;
    if hit.score < 0.30 {
        return None;
    }
    Some(PatchHit {
        x: hit.x as f64 + hit.vw as f64 / 2.0,
        y: hit.y as f64 + hit.vh as f64 / 2.0,
        w: hit.vw,
        h: hit.vh,
        score: hit.score,
    })
}

struct Patch {
    gray: Vec<u8>,
    rgb: Vec<u8>,
    on: Vec<bool>,
    w: u32,
    h: u32,
}

struct View {
    gray: Vec<u8>,
    on: Vec<bool>,
    w: u32,
    h: u32,
    n: u32,
    sum_t: i64,
    sum_t2: i64,
    sum_r: i64,
    sum_g: i64,
    sum_b: i64,
}

struct Canvas {
    gray: Vec<u8>,
    rgb: Vec<u8>,
    w: u32,
    h: u32,
}

#[derive(Clone, Copy)]
struct Hit {
    x: u32,
    y: u32,
    vw: u32,
    vh: u32,
    score: f64,
    angle: f64,
    scale: f64,
}

fn luma(p: &image::Rgba<u8>) -> u8 {
    let y =
        (9798 * u32::from(p[0]) + 19235 * u32::from(p[1]) + 3735 * u32::from(p[2]) + 16384) >> 15;
    y.min(255) as u8
}

fn canvas_of(img: &image::RgbaImage) -> Canvas {
    let (w, h) = img.dimensions();
    let n = (w * h) as usize;
    let mut gray = Vec::with_capacity(n);
    let mut rgb = Vec::with_capacity(n * 3);
    for p in img.pixels() {
        gray.push(luma(p));
        rgb.extend_from_slice(&[p[0], p[1], p[2]]);
    }
    Canvas { gray, rgb, w, h }
}

fn median_channel(img: &image::RgbaImage, ch: usize) -> u8 {
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        hist[p[ch] as usize] += 1;
    }
    let mid = (img.width() * img.height()) / 2;
    let mut acc = 0u32;
    for (value, n) in hist.iter().enumerate() {
        acc += *n;
        if acc > mid {
            return value as u8;
        }
    }
    0
}

fn color_delta(p: &image::Rgba<u8>, bg: [u8; 3]) -> u16 {
    let dr = p[0] as i32 - bg[0] as i32;
    let dg = p[1] as i32 - bg[1] as i32;
    let db = p[2] as i32 - bg[2] as i32;
    ((dr * dr + dg * dg + db * db) as f64).sqrt().min(441.0) as u16
}

fn chroma_delta(p: &image::Rgba<u8>, bg: [u8; 3]) -> u16 {
    let ps = u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) + 1;
    let bs = u32::from(bg[0]) + u32::from(bg[1]) + u32::from(bg[2]) + 1;
    let dr = i32::from(p[0]) * 255 / ps as i32 - i32::from(bg[0]) * 255 / bs as i32;
    let dg = i32::from(p[1]) * 255 / ps as i32 - i32::from(bg[1]) * 255 / bs as i32;
    ((dr * dr + dg * dg) as f64).sqrt().min(255.0) as u16
}

/// Hue carries most of the weight, so a dark knot in wood does not outrank a red object.
fn object_delta(p: &image::Rgba<u8>, bg: [u8; 3]) -> u16 {
    let rgb = u32::from(color_delta(p, bg));
    let chroma = u32::from(chroma_delta(p, bg));
    chroma.saturating_mul(4).saturating_add(rgb / 5).min(1200) as u16
}

struct Blob {
    mask: Vec<bool>,
    area: u32,
    mean: f64,
    aspect: f64,
}

fn foreground(img: &image::RgbaImage) -> Option<Patch> {
    let (w, h) = img.dimensions();
    let bg = [
        median_channel(img, 0),
        median_channel(img, 1),
        median_channel(img, 2),
    ];
    let mut dist = vec![0u16; (w * h) as usize];
    for (i, p) in img.pixels().enumerate() {
        dist[i] = object_delta(p, bg);
    }
    let x0 = w / 5;
    let y0 = h / 5;
    let x1 = w.saturating_sub(w / 5).max(x0 + 1);
    let y1 = h.saturating_sub(h / 5).max(y0 + 1);
    let mut seed = 0usize;
    let mut seed_d = 0u16;
    for y in y0..y1.min(h) {
        for x in x0..x1.min(w) {
            let i = (y * w + x) as usize;
            if dist[i] > seed_d {
                seed_d = dist[i];
                seed = i;
            }
        }
    }
    if seed_d < 28 {
        return full_patch(img);
    }
    let mut blobs = Vec::new();
    for factor in [0.14f64, 0.20, 0.30, 0.46] {
        let thr = (f64::from(seed_d) * factor).round() as u16;
        if seed_d < thr {
            continue;
        }
        if let Some(blob) = grow_from(seed, &dist, w, h, thr) {
            blobs.push(blob);
        }
    }
    let picked = blobs
        .iter()
        .filter(|blob| blob.aspect >= 0.45 && blob.mean >= f64::from(seed_d) * 0.28)
        .max_by_key(|blob| blob.area)
        .or_else(|| {
            blobs
                .iter()
                .filter(|blob| blob.aspect >= 0.45)
                .max_by_key(|blob| blob.area)
        })
        .or_else(|| blobs.iter().max_by_key(|blob| blob.area));
    let Some(blob) = picked else {
        return full_patch(img);
    };
    crop_patch(img, &blob.mask)
}

fn grow_from(seed: usize, dist: &[u16], w: u32, h: u32, thr: u16) -> Option<Blob> {
    if dist[seed] < thr {
        return None;
    }
    let mut comp = vec![false; dist.len()];
    let mut stack = vec![(seed as u32 % w, seed as u32 / w)];
    comp[seed] = true;
    let mut area = 0u32;
    let mut sum_d = 0u64;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    while let Some((px, py)) = stack.pop() {
        let i = (py * w + px) as usize;
        area += 1;
        sum_d += u64::from(dist[i]);
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
        if area > w * h / 2 {
            return None;
        }
        for (nx, ny) in [
            (px.wrapping_sub(1), py),
            (px + 1, py),
            (px, py.wrapping_sub(1)),
            (px, py + 1),
        ] {
            if nx >= w || ny >= h {
                continue;
            }
            let ni = (ny * w + nx) as usize;
            if comp[ni] || dist[ni] < thr {
                continue;
            }
            comp[ni] = true;
            stack.push((nx, ny));
        }
    }
    if area < 16 {
        return None;
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let aspect = bw.min(bh) as f64 / bw.max(bh).max(1) as f64;
    let mean = sum_d as f64 / f64::from(area);
    Some(Blob {
        mask: comp,
        area,
        mean,
        aspect,
    })
}

fn crop_patch(img: &image::RgbaImage, mask: &[bool]) -> Option<Patch> {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..h {
        for x in 0..w {
            if !mask[(y * w + x) as usize] {
                continue;
            }
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if max_x < min_x || max_y < min_y {
        return full_patch(img);
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let mut gray_px = Vec::with_capacity((bw * bh) as usize);
    let mut rgb = Vec::with_capacity((bw * bh * 3) as usize);
    let mut on = Vec::with_capacity((bw * bh) as usize);
    let mut object_px = 0u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let p = img.get_pixel(x, y);
            let keep = mask[(y * w + x) as usize];
            if keep {
                object_px += 1;
            }
            on.push(keep);
            gray_px.push(luma(p));
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
        }
    }
    if object_px < 16 {
        return full_patch(img);
    }
    Some(Patch {
        gray: gray_px,
        rgb,
        on,
        w: bw,
        h: bh,
    })
}

fn full_patch(img: &image::RgbaImage) -> Option<Patch> {
    let (w, h) = img.dimensions();
    let n = (w * h) as usize;
    let mut gray_px = Vec::with_capacity(n);
    let mut rgb = Vec::with_capacity(n * 3);
    for p in img.pixels() {
        gray_px.push(luma(p));
        rgb.extend_from_slice(&[p[0], p[1], p[2]]);
    }
    Some(Patch {
        gray: gray_px,
        rgb,
        on: vec![true; n],
        w,
        h,
    })
}

fn warp(src: &Patch, scale: f64, deg: f64) -> Option<View> {
    let (w, h) = (src.w, src.h);
    let nw = ((w as f64) * scale).round().max(1.0) as i32;
    let nh = ((h as f64) * scale).round().max(1.0) as i32;
    if nw > 96 || nh > 96 {
        return None;
    }
    let mut scaled_g = vec![0u8; (nw * nh) as usize];
    let mut scaled_rgb = vec![0u8; (nw * nh * 3) as usize];
    let mut scaled_on = vec![false; (nw * nh) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let sx = ((x as f64 + 0.5) / scale - 0.5)
                .round()
                .clamp(0.0, (w - 1) as f64) as u32;
            let sy = ((y as f64 + 0.5) / scale - 0.5)
                .round()
                .clamp(0.0, (h - 1) as f64) as u32;
            let si = (sy * w + sx) as usize;
            let di = (y * nw + x) as usize;
            scaled_g[di] = src.gray[si];
            scaled_on[di] = src.on[si];
            scaled_rgb[di * 3] = src.rgb[si * 3];
            scaled_rgb[di * 3 + 1] = src.rgb[si * 3 + 1];
            scaled_rgb[di * 3 + 2] = src.rgb[si * 3 + 2];
        }
    }
    let rad = deg.to_radians();
    let (c, s) = (rad.cos(), rad.sin());
    let cx = (nw - 1) as f64 / 2.0;
    let cy = (nh - 1) as f64 / 2.0;
    let corners = [
        (0.0, 0.0),
        ((nw - 1) as f64, 0.0),
        (0.0, (nh - 1) as f64),
        ((nw - 1) as f64, (nh - 1) as f64),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (x, y) in corners {
        let dx = x - cx;
        let dy = y - cy;
        let rx = dx * c - dy * s;
        let ry = dx * s + dy * c;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }
    let ow = (max_x - min_x).round().max(1.0) as i32 + 1;
    let oh = (max_y - min_y).round().max(1.0) as i32 + 1;
    if ow > 110 || oh > 110 {
        return None;
    }
    let ocx = (ow - 1) as f64 / 2.0;
    let ocy = (oh - 1) as f64 / 2.0;
    let mut gray_px = vec![0u8; (ow * oh) as usize];
    let mut on = vec![false; (ow * oh) as usize];
    let mut n = 0i64;
    let mut sum_t = 0i64;
    let mut sum_t2 = 0i64;
    let mut sum_r = 0i64;
    let mut sum_g = 0i64;
    let mut sum_b = 0i64;
    for y in 0..oh {
        for x in 0..ow {
            let dx = x as f64 - ocx;
            let dy = y as f64 - ocy;
            let sx = dx * c + dy * s + cx;
            let sy = -dx * s + dy * c + cy;
            let x0 = sx.round() as i32;
            let y0 = sy.round() as i32;
            if x0 < 0 || y0 < 0 || x0 >= nw || y0 >= nh {
                continue;
            }
            let si = (y0 * nw + x0) as usize;
            if !scaled_on[si] {
                continue;
            }
            let idx = (y * ow + x) as usize;
            let pix = scaled_g[si];
            gray_px[idx] = pix;
            on[idx] = true;
            let pr = scaled_rgb[si * 3] as i64;
            let pg = scaled_rgb[si * 3 + 1] as i64;
            let pb = scaled_rgb[si * 3 + 2] as i64;
            let v = pix as i64;
            n += 1;
            sum_t += v;
            sum_t2 += v * v;
            sum_r += pr;
            sum_g += pg;
            sum_b += pb;
        }
    }
    if n < 12 {
        return None;
    }
    Some(View {
        gray: gray_px,
        on,
        w: ow as u32,
        h: oh as u32,
        n: n as u32,
        sum_t,
        sum_t2,
        sum_r,
        sum_g,
        sum_b,
    })
}

fn consider(
    canvas: &Canvas,
    view: &View,
    step: u32,
    angle: f64,
    scale: f64,
    best: &mut Option<Hit>,
) {
    if canvas.w < view.w || canvas.h < view.h {
        return;
    }
    consider_window(
        canvas,
        view,
        0,
        0,
        canvas.w - view.w,
        canvas.h - view.h,
        step,
        angle,
        scale,
        best,
    );
}

fn consider_window(
    canvas: &Canvas,
    view: &View,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    step: u32,
    angle: f64,
    scale: f64,
    best: &mut Option<Hit>,
) {
    if x0 > x1 || y0 > y1 {
        return;
    }
    let step = step.max(1);
    let mut y = y0;
    while y <= y1 {
        let mut x = x0;
        while x <= x1 {
            let score = match_score(canvas, view, x, y);
            let replace = match best {
                Some(hit) => score > hit.score,
                None => true,
            };
            if replace && score.is_finite() {
                *best = Some(Hit {
                    x,
                    y,
                    vw: view.w,
                    vh: view.h,
                    score,
                    angle,
                    scale,
                });
            }
            if x == x1 {
                break;
            }
            x = (x + step).min(x1);
        }
        if y == y1 {
            break;
        }
        y = (y + step).min(y1);
    }
}

fn match_score(canvas: &Canvas, view: &View, ox: u32, oy: u32) -> f64 {
    let mut sum_s = 0i64;
    let mut sum_s2 = 0i64;
    let mut sum_st = 0i64;
    let mut sum_r = 0i64;
    let mut sum_g = 0i64;
    let mut sum_b = 0i64;
    let sw = canvas.w;
    let vw = view.w;
    for ty in 0..view.h {
        let row = ((oy + ty) * sw + ox) as usize;
        let trow = (ty * vw) as usize;
        for tx in 0..vw {
            let ti = trow + tx as usize;
            if !view.on[ti] {
                continue;
            }
            let s = canvas.gray[row + tx as usize] as i64;
            let t = view.gray[ti] as i64;
            sum_s += s;
            sum_s2 += s * s;
            sum_st += s * t;
            let si = (row + tx as usize) * 3;
            sum_r += canvas.rgb[si] as i64;
            sum_g += canvas.rgb[si + 1] as i64;
            sum_b += canvas.rgb[si + 2] as i64;
        }
    }
    let n = view.n as i64;
    let num = n * sum_st - sum_s * view.sum_t;
    let den_s = n * sum_s2 - sum_s * sum_s;
    let den_t = n * view.sum_t2 - view.sum_t * view.sum_t;
    if den_s <= 0 || den_t <= 0 {
        return -1.0;
    }
    let ncc = num as f64 / ((den_s as f64) * (den_t as f64)).sqrt();
    if ncc <= 0.0 {
        return ncc;
    }
    let dr = sum_r / n - view.sum_r / n;
    let dg = sum_g / n - view.sum_g / n;
    let db = sum_b / n - view.sum_b / n;
    let dist = ((dr * dr + dg * dg + db * db) as f64).sqrt();
    let agree = (1.0 - dist / 200.0).max(0.0);
    ncc * (0.50 + 0.50 * agree)
}
