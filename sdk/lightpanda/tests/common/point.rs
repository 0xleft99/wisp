//! Locate Yidun picture-click characters on the background image.
//!
//! Tips look like `请依次点击 "鼠" "建" "围"`. Blobs are segmented by local
//! contrast; each tip character is matched against a system CJK glyph at a
//! few sizes and rotations.

use fontdue::Font;
use image::RgbaImage;

const CJK_LO: u32 = 0x4E00;
const CJK_HI: u32 = 0x9FFF;

pub fn parse_tip_chars(tip: &str) -> Vec<char> {
    let rest = tip.split("点击").nth(1).unwrap_or("");
    rest.chars()
        .filter(|c| {
            let u = *c as u32;
            (CJK_LO..=CJK_HI).contains(&u)
        })
        .collect()
}

pub fn load_cjk_font() -> Option<Font> {
    if let Ok(path) = std::env::var("YIDUN_FONT") {
        if let Some(font) = font_from_path(&path) {
            return Some(font);
        }
    }
    const PATHS: &[&str] = &[
        "/mnt/c/Windows/Fonts/msyh.ttc",
        "/mnt/c/Windows/Fonts/msyhbd.ttc",
        "/mnt/c/Windows/Fonts/simhei.ttf",
        "/mnt/c/Windows/Fonts/simsun.ttc",
        "/mnt/c/Windows/Fonts/simfang.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansSC-Regular.otf",
    ];
    for path in PATHS {
        if let Some(font) = font_from_path(path) {
            println!("YIDUN_FONT={path}");
            return Some(font);
        }
    }
    None
}

fn font_from_path(path: &str) -> Option<Font> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 64 {
        return None;
    }
    let settings = fontdue::FontSettings {
        collection_index: 0,
        scale: 40.0,
        ..Default::default()
    };
    Font::from_bytes(bytes, settings).ok()
}

#[derive(Clone, Debug)]
struct Blob {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Blob {
    fn w(&self) -> u32 {
        self.x1.saturating_sub(self.x0).max(1)
    }
    fn h(&self) -> u32 {
        self.y1.saturating_sub(self.y0).max(1)
    }
    fn cx(&self) -> f64 {
        (self.x0 + self.x1) as f64 / 2.0
    }
    fn cy(&self) -> f64 {
        (self.y0 + self.y1) as f64 / 2.0
    }
    fn area(&self) -> u32 {
        self.w() * self.h()
    }
}

pub fn find_chars(bg: &RgbaImage, chars: &[char], font: &Font) -> Option<Vec<(f64, f64)>> {
    if chars.is_empty() || chars.len() > 6 {
        return None;
    }
    let mut blobs = popout_peaks(bg, chars.len() + 2);
    if blobs.len() < chars.len() {
        blobs = segment(bg);
        blobs.retain(|b| b.w() >= 18 && b.h() >= 18 && b.area() >= 260);
    }
    println!(
        "YIDUN_POINT_BLOBS n={} sizes={:?}",
        blobs.len(),
        blobs
            .iter()
            .map(|b| (b.w(), b.h(), b.cx() as i32, b.cy() as i32))
            .collect::<Vec<_>>()
    );
    if blobs.len() < chars.len() || blobs.len() > 16 {
        return None;
    }
    let mut scores = vec![vec![0.0f64; blobs.len()]; chars.len()];
    for (ci, ch) in chars.iter().enumerate() {
        for (bi, blob) in blobs.iter().enumerate() {
            scores[ci][bi] = score_blob(bg, blob, *ch, font);
        }
        println!("YIDUN_POINT_SCORE {ch} {:?}", scores[ci]);
    }
    let assign = best_assignment(&scores)?;
    let mut pts = Vec::with_capacity(chars.len());
    for (ci, &bi) in assign.iter().enumerate() {
        if scores[ci][bi] < 0.14 {
            println!("YIDUN_POINT_WEAK ch={} score={}", chars[ci], scores[ci][bi]);
            return None;
        }
        pts.push((blobs[bi].cx(), blobs[bi].cy()));
    }
    Some(pts)
}

fn popout_peaks(img: &RgbaImage, want: usize) -> Vec<Blob> {
    let pop = popout_map(img);
    let w = img.width();
    let h = img.height();
    let tw = 36u32;
    let th = 36u32;
    let mut peaks: Vec<(f64, u32, u32)> = Vec::new();
    let mut y = 0u32;
    while y + th < h {
        let mut x = 0u32;
        while x + tw < w {
            let mut s = 0u64;
            for gy in 0..th {
                for gx in 0..tw {
                    s += pop[((y + gy) * w + (x + gx)) as usize] as u64;
                }
            }
            let energy = s as f64 / (tw * th) as f64;
            if energy > 18.0 {
                peaks.push((energy, x + tw / 2, y + th / 2));
            }
            x += 6;
        }
        y += 6;
    }
    peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept = Vec::new();
    for (e, x, y) in peaks {
        if kept
            .iter()
            .any(|b: &Blob| (b.cx() - x as f64).hypot(b.cy() - y as f64) < 24.0)
        {
            continue;
        }
        kept.push(Blob {
            x0: x.saturating_sub(18),
            y0: y.saturating_sub(18),
            x1: (x + 18).min(w),
            y1: (y + 18).min(h),
        });
        if kept.len() >= want.max(3) {
            break;
        }
        let _ = e;
    }
    kept
}

fn segment(img: &RgbaImage) -> Vec<Blob> {
    let w = img.width();
    let h = img.height();
    if w < 40 || h < 40 {
        return Vec::new();
    }
    let has_alpha = (0..h)
        .step_by(4)
        .any(|y| (0..w).step_by(4).any(|x| img.get_pixel(x, y).0[3] < 230));
    if has_alpha {
        let mut ink = vec![0u8; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                if img.get_pixel(x, y).0[3] > 90 {
                    ink[(y * w + x) as usize] = 1;
                }
            }
        }
        return connected(ink, w, h);
    }

    // Overlaid calligraphy pops from a wide local mean; photo edges are thin
    // and drop out after a 2px opening.
    let pop = popout_map(img);
    let mut ink = vec![0u8; pop.len()];
    for (i, v) in pop.iter().enumerate() {
        if *v > 42 {
            ink[i] = 1;
        }
    }
    erode(&mut ink, w, h);
    erode(&mut ink, w, h);
    dilate(&mut ink, w, h);
    dilate(&mut ink, w, h);
    dilate(&mut ink, w, h);
    erode(&mut ink, w, h);
    connected(ink, w, h)
}

fn popout_map(img: &RgbaImage) -> Vec<u8> {
    let w = img.width();
    let h = img.height();
    let mut ir = vec![0u32; ((w + 1) * (h + 1)) as usize];
    let mut ig = vec![0u32; ir.len()];
    let mut ib = vec![0u32; ir.len()];
    let stride = w + 1;
    for y in 0..h {
        let mut rs = 0u32;
        let mut gs = 0u32;
        let mut bs = 0u32;
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            rs += p[0] as u32;
            gs += p[1] as u32;
            bs += p[2] as u32;
            let i = ((y + 1) * stride + (x + 1)) as usize;
            let above = (y * stride + (x + 1)) as usize;
            ir[i] = ir[above] + rs;
            ig[i] = ig[above] + gs;
            ib[i] = ib[above] + bs;
        }
    }
    let rad = 10i32;
    let mut out = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let x0 = x.saturating_add_signed(-rad);
            let y0 = y.saturating_add_signed(-rad);
            let x1 = (x as i32 + rad + 1).clamp(0, w as i32) as u32;
            let y1 = (y as i32 + rad + 1).clamp(0, h as i32) as u32;
            let n = (x1 - x0) * (y1 - y0);
            if n == 0 {
                continue;
            }
            let sum = |ii: &[u32]| {
                ii[(y1 * stride + x1) as usize] + ii[(y0 * stride + x0) as usize]
                    - ii[(y0 * stride + x1) as usize]
                    - ii[(y1 * stride + x0) as usize]
            };
            let p = img.get_pixel(x, y).0;
            let mr = (sum(&ir) / n) as i32;
            let mg = (sum(&ig) / n) as i32;
            let mb = (sum(&ib) / n) as i32;
            let d = (p[0] as i32 - mr)
                .unsigned_abs()
                .max((p[1] as i32 - mg).unsigned_abs())
                .max((p[2] as i32 - mb).unsigned_abs());
            out[(y * w + x) as usize] = d.min(255) as u8;
        }
    }
    out
}

fn erode(ink: &mut [u8], w: u32, h: u32) {
    let src = ink.to_vec();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            if src[(y * w + x) as usize] == 0 {
                continue;
            }
            let mut all = true;
            'n: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let i = ((y as i32 + dy) as u32 * w + (x as i32 + dx) as u32) as usize;
                    if src[i] == 0 {
                        all = false;
                        break 'n;
                    }
                }
            }
            if !all {
                ink[(y * w + x) as usize] = 0;
            }
        }
    }
}

fn dilate(ink: &mut [u8], w: u32, h: u32) {
    let src = ink.to_vec();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            if src[(y * w + x) as usize] != 0 {
                continue;
            }
            let mut hit = false;
            'n: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let i = ((y as i32 + dy) as u32 * w + (x as i32 + dx) as u32) as usize;
                    if src[i] != 0 {
                        hit = true;
                        break 'n;
                    }
                }
            }
            if hit {
                ink[(y * w + x) as usize] = 1;
            }
        }
    }
}

fn connected(ink: Vec<u8>, w: u32, h: u32) -> Vec<Blob> {
    let mut seen = vec![false; ink.len()];
    let mut blobs = Vec::new();
    let mut stack = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if ink[i] == 0 || seen[i] {
                continue;
            }
            stack.clear();
            stack.push((x, y));
            seen[i] = true;
            let mut x0 = x;
            let mut y0 = y;
            let mut x1 = x + 1;
            let mut y1 = y + 1;
            let mut area = 0u32;
            while let Some((cx, cy)) = stack.pop() {
                area += 1;
                x0 = x0.min(cx);
                y0 = y0.min(cy);
                x1 = x1.max(cx + 1);
                y1 = y1.max(cy + 1);
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx >= w || ny >= h {
                        continue;
                    }
                    let j = (ny * w + nx) as usize;
                    if ink[j] == 0 || seen[j] {
                        continue;
                    }
                    seen[j] = true;
                    stack.push((nx, ny));
                }
            }
            let bw = x1 - x0;
            let bh = y1 - y0;
            if bw < 10 || bh < 10 || bw > w / 2 || bh > h * 3 / 4 {
                continue;
            }
            if area < 90 || area > 6_000 {
                continue;
            }
            let fill = area as f64 / (bw * bh).max(1) as f64;
            if !(0.12..=0.88).contains(&fill) {
                continue;
            }
            blobs.push(Blob { x0, y0, x1, y1 });
        }
    }
    blobs.sort_by_key(|b| std::cmp::Reverse(b.area()));
    if blobs.len() > 12 {
        blobs.truncate(12);
    }
    blobs
}

fn score_blob(img: &RgbaImage, blob: &Blob, ch: char, font: &Font) -> f64 {
    let pad = 3u32;
    let x0 = blob.x0.saturating_sub(pad);
    let y0 = blob.y0.saturating_sub(pad);
    let x1 = (blob.x1 + pad).min(img.width());
    let y1 = (blob.y1 + pad).min(img.height());
    let (mask, mw, mh) = crop_mask(img, x0, y0, x1, y1);
    let px = ((mw.max(mh) as f32) * 0.9).clamp(18.0, 48.0);
    let Some((gw, gh, g)) = raster(font, ch, px) else {
        return 0.0;
    };
    let mut best = 0.0f64;
    for angle in [-28.0, -14.0, 0.0, 14.0, 28.0] {
        let (rw, rh, rot) = rotate(&g, gw, gh, angle);
        let (sw, sh, scaled) = scale_bin(&rot, rw, rh, mw, mh);
        best = best.max(iou_shift(&mask, mw, mh, &scaled, sw, sh, 3));
    }
    best
}

fn crop_mask(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> (Vec<u8>, u32, u32) {
    let w = x1 - x0;
    let h = y1 - y0;
    let mut out = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x0 + x, y0 + y).0;
            let ink = if p[3] < 230 {
                p[3] > 90
            } else {
                saturation(p) > 70 || luma(p) < 140
            };
            if ink {
                out[(y * w + x) as usize] = 1;
            }
        }
    }
    (out, w, h)
}

fn raster(font: &Font, ch: char, px: f32) -> Option<(u32, u32, Vec<u8>)> {
    let (metrics, bitmap) = font.rasterize(ch, px);
    if metrics.width < 6 || metrics.height < 6 {
        return None;
    }
    let mut bin = vec![0u8; bitmap.len()];
    for (i, v) in bitmap.iter().enumerate() {
        if *v > 90 {
            bin[i] = 1;
        }
    }
    Some((metrics.width as u32, metrics.height as u32, bin))
}

fn rotate(src: &[u8], w: u32, h: u32, deg: f64) -> (u32, u32, Vec<u8>) {
    if deg.abs() < 0.5 {
        return (w, h, src.to_vec());
    }
    let rad = deg.to_radians();
    let (s, c) = (rad.sin(), rad.cos());
    let cx = (w as f64 - 1.0) / 2.0;
    let cy = (h as f64 - 1.0) / 2.0;
    let corners = [
        (0.0, 0.0),
        (w as f64, 0.0),
        (0.0, h as f64),
        (w as f64, h as f64),
    ];
    let mut min_x = f64::MAX;
    let mut max_x = f64::MIN;
    let mut min_y = f64::MAX;
    let mut max_y = f64::MIN;
    for (x, y) in corners {
        let rx = c * (x - cx) - s * (y - cy);
        let ry = s * (x - cx) + c * (y - cy);
        min_x = min_x.min(rx);
        max_x = max_x.max(rx);
        min_y = min_y.min(ry);
        max_y = max_y.max(ry);
    }
    let nw = ((max_x - min_x).ceil() as u32).max(1);
    let nh = ((max_y - min_y).ceil() as u32).max(1);
    let mut out = vec![0u8; (nw * nh) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let dx = x as f64 + min_x;
            let dy = y as f64 + min_y;
            let sx = c * dx + s * dy + cx;
            let sy = -s * dx + c * dy + cy;
            if sx < 0.0 || sy < 0.0 {
                continue;
            }
            let ix = sx.round() as i32;
            let iy = sy.round() as i32;
            if ix >= 0 && iy >= 0 && (ix as u32) < w && (iy as u32) < h {
                out[(y * nw + x) as usize] = src[(iy as u32 * w + ix as u32) as usize];
            }
        }
    }
    (nw, nh, out)
}

fn scale_bin(src: &[u8], sw: u32, sh: u32, tw: u32, th: u32) -> (u32, u32, Vec<u8>) {
    if sw == 0 || sh == 0 || tw == 0 || th == 0 {
        return (1, 1, vec![0]);
    }
    let mut out = vec![0u8; (tw * th) as usize];
    for y in 0..th {
        let sy = y * sh / th;
        for x in 0..tw {
            let sx = x * sw / tw;
            out[(y * tw + x) as usize] = src[(sy * sw + sx) as usize];
        }
    }
    (tw, th, out)
}

fn iou_shift(a: &[u8], aw: u32, ah: u32, b: &[u8], bw: u32, bh: u32, rad: i32) -> f64 {
    if aw < 4 || ah < 4 || bw < 4 || bh < 4 {
        return 0.0;
    }
    let mut best = 0.0f64;
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            let mut both = 0i32;
            let mut na = 0i32;
            let mut nb = 0i32;
            let h = ah.min(bh);
            let w = aw.min(bw);
            for y in 0..h {
                let ay = y as i32;
                let by = y as i32 - dy;
                if by < 0 || by >= bh as i32 {
                    continue;
                }
                for x in 0..w {
                    let ax = x as i32;
                    let bx = x as i32 - dx;
                    if bx < 0 || bx >= bw as i32 {
                        continue;
                    }
                    let va = a[(ay as u32 * aw + ax as u32) as usize];
                    let vb = b[(by as u32 * bw + bx as u32) as usize];
                    na += va as i32;
                    nb += vb as i32;
                    both += (va & vb) as i32;
                }
            }
            if na < 8 || nb < 8 {
                continue;
            }
            let union = na + nb - both;
            if union <= 0 {
                continue;
            }
            let score = both as f64 / union as f64;
            if score > best {
                best = score;
            }
        }
    }
    best
}

fn best_assignment(scores: &[Vec<f64>]) -> Option<Vec<usize>> {
    let n = scores.len();
    let m = scores[0].len();
    if m < n {
        return None;
    }
    let mut best_sum = -1.0f64;
    let mut best = Vec::new();
    let mut used = vec![false; m];
    let mut cur = vec![0usize; n];
    fn rec(
        i: usize,
        n: usize,
        m: usize,
        scores: &[Vec<f64>],
        used: &mut [bool],
        cur: &mut [usize],
        acc: f64,
        best_sum: &mut f64,
        best: &mut Vec<usize>,
    ) {
        if i == n {
            if acc > *best_sum {
                *best_sum = acc;
                best.clear();
                best.extend_from_slice(cur);
            }
            return;
        }
        for j in 0..m {
            if used[j] {
                continue;
            }
            used[j] = true;
            cur[i] = j;
            rec(
                i + 1,
                n,
                m,
                scores,
                used,
                cur,
                acc + scores[i][j],
                best_sum,
                best,
            );
            used[j] = false;
        }
    }
    rec(
        0,
        n,
        m,
        scores,
        &mut used,
        &mut cur,
        0.0,
        &mut best_sum,
        &mut best,
    );
    if best.is_empty() {
        None
    } else {
        Some(best)
    }
}

fn luma(p: [u8; 4]) -> i32 {
    (p[0] as i32 * 30 + p[1] as i32 * 59 + p[2] as i32 * 11) / 100
}

fn saturation(p: [u8; 4]) -> i32 {
    let max = p[0].max(p[1]).max(p[2]) as i32;
    let min = p[0].min(p[1]).min(p[2]) as i32;
    if max == 0 {
        0
    } else {
        (max - min) * 255 / max
    }
}

pub fn paint_char(font: &Font, ch: char, px: f32) -> Option<RgbaImage> {
    let (metrics, bitmap) = font.rasterize(ch, px);
    if metrics.width < 4 || metrics.height < 4 {
        return None;
    }
    let mut img = RgbaImage::from_pixel(
        metrics.width as u32,
        metrics.height as u32,
        image::Rgba([240, 240, 240, 255]),
    );
    for y in 0..metrics.height {
        for x in 0..metrics.width {
            let v = bitmap[y * metrics.width + x];
            if v > 40 {
                img.put_pixel(x as u32, y as u32, image::Rgba([20, 20, 20, 255]));
            }
        }
    }
    Some(img)
}
