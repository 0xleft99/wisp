//! Shared pointer paths for official captcha probes.
//!
//! Captcha SDKs record `clientX/Y`, `timeStamp`, and inter-sample velocity.
//! A single ease-in-out polyline with a fixed 16 ms tick is an easy reject.

#[allow(dead_code)]
pub mod point;

#[derive(Clone, Copy)]
pub struct Step {
    pub x: f64,
    pub y: f64,
    pub wait_ms: u32,
}

pub struct Rng(u64);

impl Rng {
    pub fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(t | 1)
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn f(&mut self) -> f64 {
        (self.next() as f64) / (u64::MAX as f64)
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f()
    }

    pub fn u(&mut self, lo: u32, hi: u32) -> u32 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() as u32) % (hi - lo + 1)
    }

    pub fn sign(&mut self) -> f64 {
        if self.next() & 1 == 0 {
            -1.0
        } else {
            1.0
        }
    }
}

fn bezier(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
}

fn ease(t: f64, jitter: f64) -> f64 {
    let s = t * t * (3.0 - 2.0 * t);
    (s + (t - s) * jitter).clamp(0.0, 1.0)
}

/// Reading-like hops across the page, not a tight corner spiral.
pub fn wander_targets(rng: &mut Rng, n: usize) -> Vec<(f64, f64)> {
    let spots = [
        (140.0, 90.0),
        (420.0, 130.0),
        (760.0, 180.0),
        (980.0, 240.0),
        (640.0, 320.0),
        (380.0, 360.0),
        (540.0, 410.0),
        (720.0, 390.0),
    ];
    (0..n)
        .map(|i| {
            let (x, y) = spots[i % spots.len()];
            (x + rng.range(-28.0, 28.0), y + rng.range(-18.0, 18.0))
        })
        .collect()
}

/// Cubic path from `from` to `to` with a bowed control pair and irregular timing.
pub fn approach(rng: &mut Rng, from: (f64, f64), to: (f64, f64)) -> Vec<Step> {
    let (x0, y0) = from;
    let (x3, y3) = to;
    let dx = x3 - x0;
    let dy = y3 - y0;
    let dist = (dx * dx + dy * dy).sqrt().max(1.0);
    let nx = -dy / dist;
    let ny = dx / dist;
    let bow = rng.range(0.10, 0.26) * dist * rng.sign();
    let x1 = x0 + dx * rng.range(0.22, 0.38) + nx * bow;
    let y1 = y0 + dy * rng.range(0.22, 0.38) + ny * bow;
    let x2 = x0 + dx * rng.range(0.58, 0.78) - nx * bow * rng.range(0.35, 0.80);
    let y2 = y0 + dy * rng.range(0.58, 0.78) - ny * bow * rng.range(0.35, 0.80);
    let steps = ((8.0 + dist / 16.0).round() as i32).clamp(10, 34);
    let mix = rng.range(0.15, 0.45);
    let mut out = Vec::with_capacity(steps as usize);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let e = ease(t, mix);
        let x = bezier(x0, x1, x2, x3, e) + rng.range(-0.6, 0.6);
        let y = bezier(y0, y1, y2, y3, e) + rng.range(-0.45, 0.45);
        let mut wait = rng.u(9, 19);
        if rng.f() < 0.09 {
            wait += rng.u(18, 56);
        }
        out.push(Step {
            x,
            y,
            wait_ms: wait,
        });
    }
    out
}

pub fn hover_ms(rng: &mut Rng) -> u32 {
    rng.u(80, 210)
}

pub fn down_ms(rng: &mut Rng) -> u32 {
    rng.u(42, 92)
}

pub fn up_ms(rng: &mut Rng) -> u32 {
    rng.u(70, 150)
}

/// Horizontal drag after `pointerdown`. Starts past the 3 px threshold Yidun needs,
/// bows, then optionally overshoots and settles.
pub fn drag_x(rng: &mut Rng, sx: f64, sy: f64, gap: f64) -> Vec<Step> {
    let mut out = Vec::new();
    let start_d = 14.0_f64.min(gap * 0.18).max(4.0).min(gap);
    for d in [5.0, 9.0, start_d] {
        if d > gap {
            break;
        }
        out.push(Step {
            x: sx + d,
            y: sy + rng.range(-0.4, 0.4),
            wait_ms: rng.u(22, 38),
        });
    }
    let remain = (gap - start_d).max(0.0);
    let over = if gap > 72.0 { rng.range(1.6, 4.8) } else { 0.0 };
    let peak = gap + over;
    let steps = ((18.0 + remain / 7.0).round() as i32).clamp(20, 40);
    let bow = rng.range(0.6, 2.2) * rng.sign();
    let mix = rng.range(0.20, 0.50);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let e = ease(t, mix);
        let x = sx + start_d + (peak - start_d) * e + rng.range(-0.45, 0.45);
        let decay = 1.0 - t;
        let y = sy
            + bow * (t * std::f64::consts::PI).sin() * decay
            + (i as f64 * 0.37).cos() * 0.55 * decay
            + rng.range(-0.35, 0.35);
        let mut wait = rng.u(10, 18);
        if t > 0.35 && t < 0.62 && rng.f() < 0.10 {
            wait += rng.u(16, 48);
        }
        out.push(Step {
            x,
            y,
            wait_ms: wait,
        });
    }
    if over > 0.4 {
        for i in 1..=4 {
            let t = i as f64 / 4.0;
            out.push(Step {
                x: sx + peak + (gap - peak) * t,
                y: sy + rng.range(-0.3, 0.3),
                wait_ms: rng.u(16, 28),
            });
        }
    }
    out.push(Step {
        x: sx + gap,
        y: sy,
        wait_ms: rng.u(70, 130),
    });
    out
}
