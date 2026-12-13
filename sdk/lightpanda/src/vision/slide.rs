//! Slider gap on a still picture.
//!
//! `x` is the left edge of the gap, in pixels of the picture that was matched.
//! `bg_w` stays the width of the input background, before any strip restore.

use image::ImageEncoder;

/// Left edge of the gap, in restored-bitmap pixels.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    pub x: u32,
    pub bg_w: u32,
    pub bg_h: u32,
    /// Shape distance. A smaller score is a closer outline.
    pub score: f64,
}

/// Gap on a background that is already in reading order.
///
/// The piece may sit anywhere in the picture. `Gap::x` is that left edge.
pub fn slide_gap(bg: &[u8], piece: &[u8]) -> Option<Gap> {
    let bg = image::load_from_memory(bg).ok()?.to_rgba8();
    let piece = image::load_from_memory(piece).ok()?.to_rgba8();
    let (ow, oh) = bg.dimensions();
    locate(&bg, &piece, 0, 0, ow, oh, false)
}

/// Restore vertical strips, then measure the gap.
///
/// `name` is the permutation: each character selects the next strip, at most 32.
/// `top` and `display_h` limit the search to one horizontal band, in the same
/// pixel space as the piece. Pass `0` for both to search the whole picture.
/// `Gap::bg_w` remains the width before the restore, so a later scale uses the
/// original picture.
pub fn gap_left(bg: &[u8], piece: &[u8], name: &str, top: i32, display_h: i32) -> Option<Gap> {
    let bg = image::load_from_memory(bg).ok()?.to_rgba8();
    let piece = image::load_from_memory(piece).ok()?.to_rgba8();
    let (ow, oh) = bg.dimensions();
    let restored = restore(&bg, name)?;
    locate(&restored, &piece, top, display_h, ow, oh, true)
}

fn locate(
    bg: &image::RgbaImage,
    piece: &image::RgbaImage,
    top: i32,
    display_h: i32,
    origin_w: u32,
    origin_h: u32,
    band: bool,
) -> Option<Gap> {
    let (bw, bh) = bg.dimensions();
    let (pw, ph) = piece.dimensions();
    if pw < 8 || ph < 8 || bw < 32 || bh < 8 {
        return None;
    }
    let gray = luma(bg);
    let blurred = blur15(&gray, bw, bh);
    let (pcnt, pbox, parea) = piece_contour(piece)?;
    let phu = hu(&pcnt)?;
    let y = place_y(top, ph, bh, display_h);
    let mut cands = Vec::new();
    for thr in [36.0_f64, 24.0, 14.0] {
        let mask = dark_mask(&gray, &blurred, thr);
        for comp in components(&mask, bw, bh) {
            let Some(cnt) = trace(&comp, bw, bh) else {
                continue;
            };
            let area = poly_area(&cnt);
            if area < parea * 0.28 || area > parea * 1.8 {
                continue;
            }
            let (x, yy, w, h) = bounds(&cnt);
            if h > (ph as f64 * 1.45) as i32 || w > (pw as f64 * 1.45) as i32 {
                continue;
            }
            if band && (yy + h < y as i32 || yy > y as i32 + ph as i32) {
                continue;
            }
            let Some(blob_hu) = hu(&cnt) else {
                continue;
            };
            let sim = shape_i1(&phu, &blob_hu);
            let left = x - pbox.0;
            if left < 0 || left as u32 >= bw {
                continue;
            }
            let mean = rect_mean(&gray, bw, bh, x, yy, w, h);
            cands.push((sim, left as u32, mean));
        }
    }
    if cands.is_empty() {
        return None;
    }
    let best = cands.iter().fold(f64::MAX, |a, c| a.min(c.0));
    if best >= 0.35 {
        return None;
    }
    let mut near: Vec<_> = cands.into_iter().filter(|c| c.0 <= best + 0.04).collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.total_cmp(&b.0)));
    let (sim, left, _) = near[0];
    Some(Gap {
        x: left,
        bg_w: origin_w,
        bg_h: origin_h,
        score: sim,
    })
}

fn ranges_of(name: &str) -> Vec<usize> {
    let mut used = Vec::new();
    for (i, ch) in name.chars().enumerate() {
        if i == 32 {
            break;
        }
        let mut u = ch as u32;
        while used.contains(&((u % 32) as usize)) {
            u += 1;
        }
        used.push((u % 32) as usize);
    }
    used
}

/// PNG of `bytes` after [`gap_left`]'s strip order is applied.
pub fn restore_png(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let src = image::load_from_memory(bytes).ok()?.to_rgba8();
    let img = restore(&src, name)?;
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    enc.write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(out)
}

fn restore(src: &image::RgbaImage, name: &str) -> Option<image::RgbaImage> {
    let seq = ranges_of(name);
    if seq.is_empty() {
        return None;
    }
    let (w, h) = src.dimensions();
    let sw = w / seq.len() as u32;
    if sw == 0 {
        return None;
    }
    let mut out = image::RgbaImage::new(sw * seq.len() as u32, h);
    for (dest, src_i) in seq.iter().enumerate() {
        let from = *src_i as u32 * sw;
        if from + sw > w {
            return None;
        }
        for y in 0..h {
            for x in 0..sw {
                out.put_pixel(dest as u32 * sw + x, y, *src.get_pixel(from + x, y));
            }
        }
    }
    Some(out)
}

fn piece_contour(piece: &image::RgbaImage) -> Option<(Vec<(i32, i32)>, (i32, i32, i32, i32), f64)> {
    let (w, h) = piece.dimensions();
    let mut mask = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            if piece.get_pixel(x, y)[3] > 30 {
                mask[(y * w + x) as usize] = true;
            }
        }
    }
    close3(&mut mask, w, h);
    let cnt = trace(&mask, w, h)?;
    let area = poly_area(&cnt);
    if area < 20.0 {
        return None;
    }
    Some((cnt.clone(), bounds(&cnt), area))
}

fn dark_mask(gray: &[f64], blur: &[f64], thr: f64) -> Vec<bool> {
    gray.iter().zip(blur).map(|(g, b)| b - g > thr).collect()
}

fn components(mask: &[bool], w: u32, h: u32) -> Vec<Vec<bool>> {
    let n = (w * h) as usize;
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    let w = w as i32;
    let h = h as i32;
    for i in 0..n {
        if !mask[i] || seen[i] {
            continue;
        }
        let mut comp = vec![false; n];
        let mut stack = vec![i];
        seen[i] = true;
        let mut count = 0usize;
        while let Some(cur) = stack.pop() {
            comp[cur] = true;
            count += 1;
            let x = (cur as i32) % w;
            let y = (cur as i32) / w;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let j = (ny * w + nx) as usize;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        if count >= 12 {
            out.push(comp);
        }
    }
    out
}

fn trace(mask: &[bool], w: u32, h: u32) -> Option<Vec<(i32, i32)>> {
    let w = w as i32;
    let h = h as i32;
    let mut start = None;
    for y in 0..h {
        for x in 0..w {
            if mask[(y * w + x) as usize] {
                start = Some((x, y));
                break;
            }
        }
        if start.is_some() {
            break;
        }
    }
    let (mut x, mut y) = start?;
    const DIRS: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let mut pdir = 4usize;
    let mut contour = vec![(x, y)];
    let limit = (w * h * 4).max(64) as usize;
    for _ in 0..limit {
        let mut found = false;
        for k in 0..8 {
            let d = (pdir + k) % 8;
            let nx = x + DIRS[d].0;
            let ny = y + DIRS[d].1;
            if nx >= 0 && ny >= 0 && nx < w && ny < h && mask[(ny * w + nx) as usize] {
                x = nx;
                y = ny;
                if (x, y) == contour[0] && contour.len() > 2 {
                    return Some(contour);
                }
                contour.push((x, y));
                pdir = (d + 5) % 8;
                found = true;
                break;
            }
        }
        if !found {
            break;
        }
    }
    if contour.len() >= 8 {
        Some(contour)
    } else {
        None
    }
}

fn poly_area(pts: &[(i32, i32)]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..pts.len() {
        let (x, y) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        s += f64::from(x) * f64::from(y1) - f64::from(x1) * f64::from(y);
    }
    s.abs() / 2.0
}

fn bounds(pts: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    let mut x0 = i32::MAX;
    let mut y0 = i32::MAX;
    let mut x1 = i32::MIN;
    let mut y1 = i32::MIN;
    for (x, y) in pts {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    (x0, y0, x1 - x0 + 1, y1 - y0 + 1)
}

fn hu(pts: &[(i32, i32)]) -> Option<[f64; 7]> {
    let m = moments(pts)?;
    let (m00, m10, m01, m20, m11, m02, m30, m21, m12, m03) = m;
    if m00.abs() < 1.0 {
        return None;
    }
    let cx = m10 / m00;
    let cy = m01 / m00;
    let mu20 = m20 - cx * m10;
    let mu02 = m02 - cy * m01;
    let mu11 = m11 - m10 * m01 / m00;
    let mu30 = m30 - 3.0 * cx * m20 + 2.0 * cx.powi(3) * m00;
    let mu03 = m03 - 3.0 * cy * m02 + 2.0 * cy.powi(3) * m00;
    let mu21 = m21 - cy * m20 - 2.0 * cx * m11 + 2.0 * cx.powi(2) * m01;
    let mu12 = m12 - cx * m02 - 2.0 * cy * m11 + 2.0 * cy.powi(2) * m10;
    let nu = |mu: f64, p: i32, q: i32| mu / m00.powf(1.0 + f64::from(p + q) / 2.0);
    let n20 = nu(mu20, 2, 0);
    let n02 = nu(mu02, 0, 2);
    let n11 = nu(mu11, 1, 1);
    let n30 = nu(mu30, 3, 0);
    let n03 = nu(mu03, 0, 3);
    let n21 = nu(mu21, 2, 1);
    let n12 = nu(mu12, 1, 2);
    let a = n30 - 3.0 * n12;
    let b = 3.0 * n21 - n03;
    let c = n30 + n12;
    let d = n21 + n03;
    Some([
        n20 + n02,
        (n20 - n02).powi(2) + 4.0 * n11.powi(2),
        a.powi(2) + b.powi(2),
        c.powi(2) + d.powi(2),
        a * c * (c.powi(2) - 3.0 * d.powi(2)) + b * d * (3.0 * c.powi(2) - d.powi(2)),
        (n20 - n02) * (c.powi(2) - d.powi(2)) + 4.0 * n11 * c * d,
        b * c * (c.powi(2) - 3.0 * d.powi(2)) - a * d * (3.0 * c.powi(2) - d.powi(2)),
    ])
}

fn moments(pts: &[(i32, i32)]) -> Option<(f64, f64, f64, f64, f64, f64, f64, f64, f64, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let mut a00 = 0.0;
    let mut a10 = 0.0;
    let mut a01 = 0.0;
    let mut a20 = 0.0;
    let mut a11 = 0.0;
    let mut a02 = 0.0;
    let mut a30 = 0.0;
    let mut a21 = 0.0;
    let mut a12 = 0.0;
    let mut a03 = 0.0;
    for i in 0..pts.len() {
        let (x, y) = (f64::from(pts[i].0), f64::from(pts[i].1));
        let (x1, y1) = (
            f64::from(pts[(i + 1) % pts.len()].0),
            f64::from(pts[(i + 1) % pts.len()].1),
        );
        let d = x * y1 - x1 * y;
        a00 += d;
        a10 += d * (x + x1);
        a01 += d * (y + y1);
        a20 += d * (x * x + x * x1 + x1 * x1);
        a11 += d * (2.0 * x * y + x * y1 + x1 * y + 2.0 * x1 * y1);
        a02 += d * (y * y + y * y1 + y1 * y1);
        a30 += d * (x.powi(3) + x * x * x1 + x * x1 * x1 + x1.powi(3));
        a21 += d * (x * x * (3.0 * y + y1) + 2.0 * x * x1 * (y + y1) + x1 * x1 * (y + 3.0 * y1));
        a12 += d * (y * y * (3.0 * x + x1) + 2.0 * y * y1 * (x + x1) + y1 * y1 * (x + 3.0 * x1));
        a03 += d * (y.powi(3) + y * y * y1 + y * y1 * y1 + y1.powi(3));
    }
    if a00 < 0.0 {
        a00 = -a00;
        a10 = -a10;
        a01 = -a01;
        a20 = -a20;
        a11 = -a11;
        a02 = -a02;
        a30 = -a30;
        a21 = -a21;
        a12 = -a12;
        a03 = -a03;
    }
    Some((
        a00 / 2.0,
        a10 / 6.0,
        a01 / 6.0,
        a20 / 12.0,
        a11 / 24.0,
        a02 / 12.0,
        a30 / 20.0,
        a21 / 60.0,
        a12 / 60.0,
        a03 / 20.0,
    ))
}

fn shape_i1(a: &[f64; 7], b: &[f64; 7]) -> f64 {
    let mut sum = 0.0;
    for i in 0..7 {
        // OpenCV ignores Hu terms smaller than about 1e-5. Those terms
        // swing with a one-pixel contour change and drown the real distance.
        if a[i].abs() <= 1.0e-5 || b[i].abs() <= 1.0e-5 {
            continue;
        }
        let ma = a[i].signum() * a[i].abs().log10();
        let mb = b[i].signum() * b[i].abs().log10();
        sum += (1.0 / ma - 1.0 / mb).abs();
    }
    sum
}

fn rect_mean(gray: &[f64], bw: u32, bh: u32, x: i32, y: i32, w: i32, h: i32) -> f64 {
    let mut sum = 0.0;
    let mut n = 0.0;
    for yy in y..(y + h) {
        for xx in x..(x + w) {
            if xx < 0 || yy < 0 || xx >= bw as i32 || yy >= bh as i32 {
                continue;
            }
            sum += gray[(yy as u32 * bw + xx as u32) as usize];
            n += 1.0;
        }
    }
    if n == 0.0 {
        255.0
    } else {
        sum / n
    }
}

fn close3(mask: &mut [bool], w: u32, h: u32) {
    let grown = dilate3(mask, w, h);
    let shrunk = erode3(&grown, w, h);
    mask.copy_from_slice(&shrunk);
}

fn dilate3(mask: &[bool], w: u32, h: u32) -> Vec<bool> {
    let mut out = mask.to_vec();
    let w = w as i32;
    let h = h as i32;
    for y in 0..h {
        for x in 0..w {
            let mut on = false;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx >= 0 && ny >= 0 && nx < w && ny < h && mask[(ny * w + nx) as usize] {
                        on = true;
                    }
                }
            }
            out[(y * w + x) as usize] = on;
        }
    }
    out
}

fn erode3(mask: &[bool], w: u32, h: u32) -> Vec<bool> {
    let mut out = vec![false; mask.len()];
    let w = w as i32;
    let h = h as i32;
    for y in 0..h {
        for x in 0..w {
            let mut on = true;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h || !mask[(ny * w + nx) as usize] {
                        on = false;
                    }
                }
            }
            out[(y * w + x) as usize] = on;
        }
    }
    out
}

fn luma(img: &image::RgbaImage) -> Vec<f64> {
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            // Same integer gray as OpenCV COLOR_RGB2GRAY.
            let y =
                (9798 * u32::from(p[0]) + 19235 * u32::from(p[1]) + 3735 * u32::from(p[2]) + 16384)
                    >> 15;
            out.push(f64::from(y.min(255)));
        }
    }
    out
}

fn blur15(gray: &[f64], w: u32, h: u32) -> Vec<f64> {
    let sigma = 2.6_f64;
    let mut kernel = [0.0; 15];
    let mut sum = 0.0;
    for i in -7..=7 {
        let v = (-(i as f64 * i as f64) / (2.0 * sigma * sigma)).exp();
        kernel[(i + 7) as usize] = v;
        sum += v;
    }
    for v in &mut kernel {
        *v /= sum;
    }
    let n = (w * h) as usize;
    let mut tmp = vec![0.0; n];
    let mut out = vec![0.0; n];
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..hi {
        for x in 0..wi {
            let mut acc = 0.0;
            for k in -7..=7 {
                let xx = reflect(x + k, wi);
                acc += gray[(y as u32 * w + xx) as usize] * kernel[(k + 7) as usize];
            }
            tmp[(y as u32 * w + x as u32) as usize] = acc;
        }
    }
    for y in 0..hi {
        for x in 0..wi {
            let mut acc = 0.0;
            for k in -7..=7 {
                let yy = reflect(y + k, hi);
                acc += tmp[(yy * w + x as u32) as usize] * kernel[(k + 7) as usize];
            }
            out[(y as u32 * w + x as u32) as usize] = acc;
        }
    }
    out
}

fn reflect(i: i32, n: i32) -> u32 {
    if n <= 1 {
        return 0;
    }
    let mut i = i;
    while i < 0 || i >= n {
        if i < 0 {
            i = -i;
        } else {
            i = 2 * n - 2 - i;
        }
    }
    i as u32
}

fn place_y(top: i32, ph: u32, bh: u32, display_h: i32) -> u32 {
    let raw = top.max(0) as u32;
    let y = if display_h > 0 && bh != display_h as u32 {
        (f64::from(raw) * f64::from(bh) / f64::from(display_h as u32)).round() as u32
    } else {
        raw
    };
    if ph >= bh {
        0
    } else {
        y.min(bh - ph)
    }
}
