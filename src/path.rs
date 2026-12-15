//! Smooth constant-speed paths built from chained cubic Bézier segments.

use macroquad::prelude::*;

#[derive(Clone)]
pub struct Path {
    pts: Vec<Vec2>,
    cum: Vec<f32>,
    pub len: f32,
}

fn bez(a: Vec2, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
}

impl Path {
    /// `ctrl` holds 3n+1 points: start, then (c1, c2, end) per segment.
    pub fn new(ctrl: &[Vec2]) -> Path {
        let mut pts = vec![ctrl[0]];
        let mut i = 0;
        while i + 3 < ctrl.len() {
            for s in 1..=32 {
                let t = s as f32 / 32.0;
                pts.push(bez(ctrl[i], ctrl[i + 1], ctrl[i + 2], ctrl[i + 3], t));
            }
            i += 3;
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        cum.push(0.0);
        for w in pts.windows(2) {
            acc += w[0].distance(w[1]);
            cum.push(acc);
        }
        Path { pts, cum, len: acc }
    }

    pub fn at(&self, d: f32) -> Vec2 {
        if d <= 0.0 {
            return self.pts[0];
        }
        if d >= self.len {
            return *self.pts.last().unwrap();
        }
        let i = match self.cum.binary_search_by(|v| v.partial_cmp(&d).unwrap()) {
            Ok(i) => return self.pts[i],
            Err(i) => i,
        };
        let (d0, d1) = (self.cum[i - 1], self.cum[i]);
        let t = if d1 > d0 { (d - d0) / (d1 - d0) } else { 0.0 };
        self.pts[i - 1].lerp(self.pts[i], t)
    }
}

pub fn mirror(ctrl: &[Vec2], w: f32) -> Vec<Vec2> {
    ctrl.iter().map(|p| vec2(w - p.x, p.y)).collect()
}
