//! The living grid under the play-field: a sheet of springs that shots ripple,
//! explosions punch through and bosses bend. Purely visual; no rules read it.

use crate::r3d;
use macroquad::prelude::*;

const COLS: usize = 45;
const ROWS: usize = 33;
const X0: f32 = -250.0;
const STEP: f32 = 25.0;

pub struct Grid {
    off: Vec<Vec3>,
    vel: Vec<Vec3>,
}

fn home(i: usize, j: usize) -> Vec2 {
    vec2(X0 + i as f32 * STEP, j as f32 * STEP)
}

impl Default for Grid {
    fn default() -> Self {
        Grid { off: vec![Vec3::ZERO; COLS * ROWS], vel: vec![Vec3::ZERO; COLS * ROWS] }
    }
}

impl Grid {
    fn each(&mut self, p: Vec2, r: f32, mut f: impl FnMut(Vec2, f32, &mut Vec3)) {
        let lo = |v: f32, o: f32| (((v - r - o) / STEP).floor().max(0.0)) as usize;
        let hi = |v: f32, o: f32, n: usize| ((((v + r - o) / STEP).ceil()).max(0.0) as usize).min(n);
        for j in lo(p.y, 0.0)..hi(p.y, 0.0, ROWS) {
            for i in lo(p.x, X0)..hi(p.x, X0, COLS) {
                let d = home(i, j) - p;
                let k = 1.0 - d.length() / r;
                if k > 0.0 {
                    f(d.normalize_or_zero(), k, &mut self.vel[j * COLS + i]);
                }
            }
        }
    }

    /// A blast: shoves the sheet outward and down.
    pub fn punch(&mut self, p: Vec2, power: f32, r: f32) {
        self.each(p, r, |dir, k, v| *v += (dir * power * k).extend(-power * 1.3 * k * k));
    }

    /// A steady pull toward a point (gravity wells, bosses). Call every step.
    pub fn pull(&mut self, p: Vec2, power: f32, r: f32, dt: f32) {
        self.each(p, r, |dir, k, v| *v += (-dir * power * k * dt).extend(-power * 0.8 * k * dt));
    }

    /// Something moving fast drags the sheet along behind it.
    pub fn drag(&mut self, p: Vec2, vel: Vec2, r: f32, dt: f32) {
        self.each(p, r, |_, k, v| *v += (vel * k * dt * 3.0).extend(0.0));
    }

    pub fn update(&mut self, dt: f32) {
        let damp = (-dt * 3.2).exp();
        for j in 0..ROWS {
            for i in 0..COLS {
                let k = j * COLS + i;
                let o = self.off[k];
                let mut near = Vec3::ZERO;
                let mut n = 0.0;
                if i > 0 {
                    near += self.off[k - 1];
                    n += 1.0;
                }
                if i + 1 < COLS {
                    near += self.off[k + 1];
                    n += 1.0;
                }
                if j > 0 {
                    near += self.off[k - COLS];
                    n += 1.0;
                }
                if j + 1 < ROWS {
                    near += self.off[k + COLS];
                    n += 1.0;
                }
                self.vel[k] = (self.vel[k] + ((near / n - o) * 420.0 - o * 26.0) * dt) * damp;
            }
        }
        for (o, v) in self.off.iter_mut().zip(&self.vel) {
            *o = (*o + *v * dt).clamp(Vec3::new(-60.0, -60.0, -260.0), Vec3::new(60.0, 60.0, 160.0));
        }
    }

    /// Draw inside an additive material. `half` is the arena half-width.
    pub fn draw(&self, tex: &Texture2D, c: Vec3, power: f32, half: f32, centre: Vec2) {
        let pt = |i: usize, j: usize| {
            let o = self.off[j * COLS + i];
            (r3d::project(home(i, j) + o.truncate(), o.z - 26.0, centre), o.length())
        };
        let mut verts: Vec<Vertex> = Vec::with_capacity(3200);
        let mut idx: Vec<u16> = Vec::with_capacity(4800);
        let flush = |verts: &mut Vec<Vertex>, idx: &mut Vec<u16>| {
            if !idx.is_empty() {
                draw_mesh(&Mesh { vertices: std::mem::take(verts), indices: std::mem::take(idx), texture: Some(tex.clone()) });
            }
        };
        let mut line = |a: (Vec2, f32), b: (Vec2, f32), major: bool| {
            let (l, r) = (300.0 - half, 300.0 + half);
            if a.0.x.max(b.0.x) < l || a.0.x.min(b.0.x) > r {
                return;
            }
            let dir = (b.0 - a.0).normalize_or_zero();
            let nrm = vec2(-dir.y, dir.x) * if major { 2.3 } else { 1.6 };
            let col = |e: f32| {
                let h = (e / 34.0).min(1.0);
                let q = c.lerp(Vec3::ONE, h * 0.55) * power * (if major { 0.42 } else { 0.22 } + h * 0.9);
                Color::new(q.x, q.y, q.z, 1.0)
            };
            let n = verts.len() as u16;
            let mut v = |p: Vec2, u: f32, e: f32| verts.push(Vertex::new(p.x, p.y, 0.0, u, 0.5, col(e)));
            v(a.0 - nrm, 0.0, a.1);
            v(a.0 + nrm, 1.0, a.1);
            v(b.0 - nrm, 0.0, b.1);
            v(b.0 + nrm, 1.0, b.1);
            idx.extend_from_slice(&[n, n + 1, n + 2, n + 2, n + 1, n + 3]);
            if idx.len() >= 4800 {
                flush(&mut verts, &mut idx);
            }
        };
        for j in 0..ROWS {
            for i in 0..COLS {
                if i + 1 < COLS {
                    line(pt(i, j), pt(i + 1, j), j % 4 == 0);
                }
                if j + 1 < ROWS {
                    line(pt(i, j), pt(i, j + 1), (i + 2) % 4 == 0);
                }
            }
        }
        flush(&mut verts, &mut idx);
    }
}
