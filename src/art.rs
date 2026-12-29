//! Procedural sprite foundry.
//!
//! Every ship, alien and effect is baked at start-up from signed-distance shapes.
//! Each shape carries a height profile and a material, and the baker lights it
//! per pixel (key light, magenta fill, rim, specular, fake environment
//! reflection), so sprites get real bevels, panel lines, glass and glowing parts.

use crate::hero::{Hero, HeroData};
use crate::r3d::{rock, solid, Env, Model, ModelData, Renderer};
use macroquad::prelude::*;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use std::f32::consts::{PI, TAU};

// ───────────────────────── math helpers ─────────────────────────

fn v(x: f32, y: f32) -> Vec2 {
    vec2(x, y)
}

fn circle(p: Vec2, c: Vec2, r: f32) -> f32 {
    p.distance(c) - r
}

fn ellipse(p: Vec2, c: Vec2, r: Vec2) -> f32 {
    let q = (p - c) / r;
    (q.length() - 1.0) * r.min_element()
}

fn capsule(p: Vec2, a: Vec2, b: Vec2, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).length() - r
}

fn poly(p: Vec2, pts: &[Vec2]) -> f32 {
    let n = pts.len();
    let mut d = (p - pts[0]).length_squared();
    let mut s = 1.0;
    let mut j = n - 1;
    for i in 0..n {
        let e = pts[j] - pts[i];
        let w = p - pts[i];
        let b = w - e * (w.dot(e) / e.dot(e)).clamp(0.0, 1.0);
        d = d.min(b.length_squared());
        let c1 = p.y >= pts[i].y;
        let c2 = p.y < pts[j].y;
        let c3 = e.x * w.y > e.y * w.x;
        if (c1 && c2 && c3) || (!c1 && !c2 && !c3) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

fn rot(p: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// Rounded bevel profile: 0 at the edge, 1 once `w` units inside.
fn bevel(d: f32, w: f32) -> f32 {
    let x = (-d / w).clamp(0.0, 1.0);
    (1.0 - (1.0 - x) * (1.0 - x)).sqrt()
}

fn hash(x: i32, y: i32, seed: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263))
        .wrapping_add((seed as u32).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0xFFFFFF) as f32 / 16777215.0
}

fn vnoise(p: Vec2, seed: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let a = hash(x, y, seed);
    let b = hash(x + 1, y, seed);
    let c = hash(x, y + 1, seed);
    let d = hash(x + 1, y + 1, seed);
    let ab = a + (b - a) * u.x;
    let cd = c + (d - c) * u.x;
    ab + (cd - ab) * u.y
}

pub(crate) fn fbm(p: Vec2, oct: i32, seed: i32) -> f32 {
    let mut s = 0.0;
    let mut a = 0.5;
    let mut q = p;
    for o in 0..oct {
        s += a * vnoise(q, seed + o * 17);
        q = rot(q, 0.7) * 2.03 + vec2(3.1, 1.7);
        a *= 0.5;
    }
    s
}

pub(crate) fn mix3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ───────────────────────── surfaces & lighting ─────────────────────────

#[derive(Clone, Copy)]
pub(crate) struct Surf {
    pub h: f32,
    pub col: Vec3,
    pub spec: f32,
    pub shin: f32,
    pub env: f32,
    pub emit: Vec3,
    pub a: f32,
}

impl Surf {
    fn new(h: f32, col: Vec3) -> Surf {
        Surf { h, col, spec: 0.35, shin: 28.0, env: 0.0, emit: Vec3::ZERO, a: 1.0 }
    }
    fn metal(mut self, spec: f32, shin: f32, env: f32) -> Surf {
        self.spec = spec;
        self.shin = shin;
        self.env = env;
        self
    }
    fn glow(mut self, e: Vec3) -> Surf {
        self.emit = e;
        self
    }
}

fn light(s: &Surf, n: Vec3) -> Vec3 {
    let l1 = vec3(-0.45, -0.7, 0.6).normalize();
    let l2 = vec3(0.6, 0.55, 0.45).normalize();
    let view = vec3(0.0, 0.0, 1.0);
    let hv = (l1 + view).normalize();
    let d1 = n.dot(l1).max(0.0);
    let d2 = n.dot(l2).max(0.0);
    let amb = 0.16 + 0.12 * n.z;
    let sp = n.dot(hv).max(0.0).powf(s.shin) * s.spec;
    let rim = (1.0 - n.z).max(0.0).powi(2);
    let r = 2.0 * n.z * n - view;
    let sky = mix3(vec3(0.10, 0.04, 0.16), vec3(0.55, 0.78, 1.0), (-r.y * 0.5 + 0.5).clamp(0.0, 1.0));
    let env = sky * (0.6 + 0.4 * (r.x * 6.0).sin().abs());
    s.col * (amb + d1 * 1.0)
        + s.col * vec3(0.95, 0.35, 0.8) * d2 * 0.35
        + Vec3::splat(sp)
        + vec3(0.35, 0.55, 1.0) * rim * 0.3
        + env * s.env
        + s.emit
}

/// Bake a lit sprite. `extent` = half-width of the design space in units.
fn bake(size: u16, extent: f32, f: impl Fn(Vec2) -> Option<Surf>) -> Texture2D {
    bake_wh(size, size, extent, extent, f)
}

/// Bake a lit sprite of `w`x`h` pixels covering [-ex,ex]x[-ey,ey] (same scale on both axes).
#[allow(dead_code)]
fn bake_wh(w: u16, h: u16, ex: f32, ey: f32, f: impl Fn(Vec2) -> Option<Surf>) -> Texture2D {
    finish(bake_img(w, h, ex, ey, f))
}

/// Bake a lit image of `w`x`h` pixels covering [-ex,ex]x[-ey,ey] (same scale on both axes).
fn bake_img(w: u16, h: u16, ex: f32, ey: f32, f: impl Fn(Vec2) -> Option<Surf>) -> Image {
    let mut img = Image::gen_image_color(w, h, Color::new(0.0, 0.0, 0.0, 0.0));
    let k = 2.0 * ex / w as f32;
    let _ = ey;
    let ss = 2;
    let e = k * 0.5;
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let mut acc = Vec3::ZERO;
            let mut alpha = 0.0;
            for sy in 0..ss {
                for sx in 0..ss {
                    let p = v(
                        -ex + (x as f32 + (sx as f32 + 0.5) / ss as f32) * k,
                        -ey + (y as f32 + (sy as f32 + 0.5) / ss as f32) * k,
                    );
                    if let Some(s) = f(p) {
                        let hh = |q: Vec2| f(q).map(|t| t.h).unwrap_or(s.h - e * 1.5);
                        let gx = (hh(p + v(e, 0.0)) - hh(p - v(e, 0.0))) / (2.0 * e);
                        let gy = (hh(p + v(0.0, e)) - hh(p - v(0.0, e))) / (2.0 * e);
                        let n = vec3(-gx, -gy, 1.0).normalize();
                        let c = light(&s, n);
                        acc += c * s.a;
                        alpha += s.a;
                    }
                }
            }
            let n = (ss * ss) as f32;
            if alpha > 0.0 {
                let c = acc / alpha;
                img.set_pixel(x, y, Color::new(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), alpha / n));
            }
        }
    }
    img
}

fn finish(img: Image) -> Texture2D {
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    t
}

/// Unlit texture from a colour function over the unit square [-1,1]².
fn paint(w: u16, h: u16, f: impl Fn(Vec2) -> Vec4) -> Texture2D {
    let mut img = Image::gen_image_color(w, h, Color::new(0.0, 0.0, 0.0, 0.0));
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let p = v((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, (y as f32 + 0.5) / h as f32 * 2.0 - 1.0);
            let c = f(p);
            img.set_pixel(x, y, Color::new(c.x.clamp(0., 1.), c.y.clamp(0., 1.), c.z.clamp(0., 1.), c.w.clamp(0., 1.)));
        }
    }
    finish(img)
}

// ───────────────────────── designs ─────────────────────────

const GUNMETAL: Vec3 = Vec3::new(0.30, 0.34, 0.44);
const TITANIUM: Vec3 = Vec3::new(0.80, 0.83, 0.88);
const DARK: Vec3 = Vec3::new(0.10, 0.11, 0.14);

fn groove(h: &mut f32, col: &mut Vec3, dist: f32, w: f32) {
    if dist.abs() < w {
        *h -= 0.9;
        *col *= 0.45;
    }
}

/// Player interceptor. Nose points up (-y). Extent 64.
fn player(p: Vec2, flame: f32) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let wear = 0.84 + 0.16 * fbm(p * 0.18, 4, 3);
    let mut out = None;

    // swept wings
    let wing = poly(ax, &[v(6.0, -16.0), v(46.0, 20.0), v(48.0, 34.0), v(38.0, 38.0), v(14.0, 30.0), v(6.0, 30.0)]);
    if wing < 0.0 {
        let mut h = bevel(wing, 5.0) * 3.0;
        let mut col = GUNMETAL * wear;
        let mut emit = Vec3::ZERO;
        let stripe = ax.y - (ax.x * 0.62 + 6.0);
        if stripe.abs() < 2.2 && ax.x > 17.0 {
            col = vec3(0.1, 0.8, 1.0);
            emit = vec3(0.05, 0.45, 0.6);
        }
        groove(&mut h, &mut col, ax.x - 28.0, 0.55);
        groove(&mut h, &mut col, ax.y - 27.0 + (ax.x - 14.0) * 0.1, 0.5);
        // rivets
        let rv = v(((ax.x - 2.0) / 5.0).fract() - 0.5, 0.0).length();
        if (ax.y - 33.0).abs() < 0.9 && rv < 0.15 && ax.x > 14.0 {
            h += 0.3;
            col = TITANIUM;
        }
        out = Some(Surf::new(h, col).metal(0.55, 34.0, 0.18).glow(emit));
    }
    // wing cannons
    let gun = capsule(ax, v(24.0, -8.0), v(24.0, 18.0), 2.4);
    if gun < 0.0 {
        let mut s = Surf::new(3.0 + bevel(gun, 2.4) * 2.0, DARK * 1.4).metal(0.9, 60.0, 0.3);
        if ax.y < -5.0 {
            s.emit = vec3(0.2, 0.6, 1.0) * 0.6;
        }
        out = Some(s);
    }
    // engine nacelles
    let pod = capsule(ax, v(10.0, 18.0), v(10.0, 42.0), 6.5);
    if pod < 0.0 {
        let mut col = vec3(0.22, 0.24, 0.3) * wear;
        let mut h = 4.0 + bevel(pod, 5.0) * 4.0;
        groove(&mut h, &mut col, ax.y - 30.0, 0.5);
        out = Some(Surf::new(h, col).metal(0.7, 40.0, 0.25));
    }
    // fuselage
    let fus = poly(p, &[
        v(0.0, -60.0), v(7.0, -42.0), v(12.0, -12.0), v(13.0, 18.0), v(10.0, 38.0),
        v(-10.0, 38.0), v(-13.0, 18.0), v(-12.0, -12.0), v(-7.0, -42.0),
    ]);
    if fus < 0.0 {
        let mut h = 6.0 + bevel(fus, 9.0) * 8.0;
        let mut col = TITANIUM * (0.9 + 0.1 * wear);
        groove(&mut h, &mut col, p.y + 34.0, 0.5);
        groove(&mut h, &mut col, p.y - 4.0, 0.5);
        groove(&mut h, &mut col, p.y - 26.0, 0.5);
        groove(&mut h, &mut col, p.x, 0.35 * smooth(10.0, 20.0, p.y));
        if p.y < -46.0 {
            col = vec3(0.95, 0.25, 0.45); // nose cap
        }
        if (p.y - 12.0).abs() < 3.0 {
            col = vec3(0.1, 0.75, 1.0) * 0.9;
        }
        out = Some(Surf::new(h, col).metal(0.65, 44.0, 0.22));
    }
    // canopy
    let can = ellipse(p, v(0.0, -18.0), v(5.6, 14.0));
    if can < 0.0 {
        let mut s = Surf::new(14.0 + bevel(can, 4.0) * 3.0, vec3(0.02, 0.07, 0.16)).metal(1.4, 90.0, 0.75);
        if (p.x + 2.2 - (p.y + 18.0) * 0.12).abs() < 0.9 && p.y < -14.0 {
            s.emit = vec3(0.6, 0.85, 1.0) * 0.5;
        }
        out = Some(s);
    }
    // engine nozzles (emissive)
    let noz = circle(ax, v(10.0, 44.0), 4.6);
    if noz < 0.0 {
        let hot = 1.0 - (-noz / 4.6);
        out = Some(Surf::new(5.0, vec3(0.3, 0.8, 1.0)).glow(mix3(vec3(0.2, 0.7, 1.0), vec3(1.0, 1.0, 1.0), 1.0 - hot) * (1.0 + flame)));
    }
    // nav lights
    if circle(p, v(-43.0, 33.0), 2.3) < 0.0 {
        out = Some(Surf::new(3.0, vec3(1.0, 0.2, 0.3)).glow(vec3(1.4, 0.2, 0.3)));
    }
    if circle(p, v(43.0, 33.0), 2.3) < 0.0 {
        out = Some(Surf::new(3.0, vec3(0.2, 1.0, 0.4)).glow(vec3(0.2, 1.4, 0.4)));
    }
    out
}

/// Chitin material helper with iridescent sheen.
fn chitin(base: Vec3, p: Vec2, h: f32, seed: i32) -> Surf {
    let n = fbm(p * 0.25, 4, seed);
    let col = base * (0.75 + 0.5 * n);
    Surf::new(h, col).metal(1.0, 55.0, 0.35)
}

/// Drone: the basic hive insect. Faces down (+y). Extent 32.
fn drone(p: Vec2, flap: f32, carrier: bool) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let base = if carrier { vec3(0.95, 0.62, 0.12) } else { vec3(0.80, 0.10, 0.48) };
    let eye = if carrier { vec3(1.6, 1.2, 0.3) } else { vec3(1.6, 0.35, 0.9) };
    let mut out = None;
    // membrane wings
    let wa = 0.25 + flap * 0.55;
    let q = rot(ax - v(8.0, -3.0), -wa);
    let wing = ellipse(q, v(13.0, 0.0), v(14.0, 6.5));
    if wing < 0.0 {
        let vein = ((q.x * 0.45).fract() - 0.5).abs() < 0.07 || q.y.abs() < 0.5;
        let mut s = Surf::new(1.0 + bevel(wing, 3.0), vec3(0.55, 0.45, 0.95)).metal(1.2, 70.0, 0.5);
        s.a = 0.62;
        if vein {
            s.col = vec3(0.9, 0.6, 1.0);
            s.a = 0.9;
            s.emit = base * 0.25;
        }
        out = Some(s);
    }
    // legs
    for (a, b) in [(v(6.0, 2.0), v(13.0, 10.0)), (v(6.0, -3.0), v(14.0, -6.0))] {
        let l = capsule(ax, a, b, 1.2);
        if l < 0.0 {
            out = Some(Surf::new(2.0, DARK * 2.0).metal(0.8, 40.0, 0.2));
        }
    }
    // abdomen
    let ab = ellipse(p, v(0.0, -12.0), v(7.0, 9.0));
    if ab < 0.0 {
        let mut s = chitin(base * 0.8, p, 3.0 + bevel(ab, 6.0) * 5.0, 11);
        if ((p.y + 12.0) / 3.5).fract() < 0.18 {
            s.h -= 0.8;
            s.col *= 0.4;
        }
        if carrier {
            s.emit = vec3(1.0, 0.55, 0.1) * (0.4 + 0.6 * smooth(6.0, 0.0, -ab).max(0.0));
        }
        out = Some(s);
    }
    // thorax
    let th = ellipse(p, v(0.0, 1.0), v(9.0, 9.0));
    if th < 0.0 {
        let mut s = chitin(base, p, 5.0 + bevel(th, 7.0) * 6.0, 5);
        if p.x.abs() < 0.6 {
            s.h -= 0.6;
            s.col *= 0.5;
        }
        out = Some(s);
    }
    // head
    let hd = ellipse(p, v(0.0, 12.0), v(6.5, 5.5));
    if hd < 0.0 {
        out = Some(chitin(base * 0.6, p, 6.0 + bevel(hd, 4.0) * 3.0, 7));
    }
    // compound eyes
    let ey = circle(ax, v(3.6, 13.5), 2.3);
    if ey < 0.0 {
        out = Some(Surf::new(9.5 + bevel(ey, 2.3) * 1.5, eye * 0.4).metal(1.5, 90.0, 0.4).glow(eye * 0.7));
    }
    // mandibles
    let md = capsule(ax, v(2.5, 16.0), v(4.5, 21.0), 1.3);
    if md < 0.0 {
        out = Some(Surf::new(5.0, DARK * 2.5).metal(1.0, 60.0, 0.3));
    }
    out
}

/// Stinger: striped wasp. Faces down. Extent 32.
fn stinger(p: Vec2, flap: f32) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let yel = vec3(0.85, 0.95, 0.15);
    let mut out = None;
    let wa = -0.5 - flap * 0.5;
    let q = rot(ax - v(5.0, 2.0), wa);
    let wing = ellipse(q, v(14.0, 0.0), v(15.0, 4.2));
    if wing < 0.0 {
        let mut s = Surf::new(1.0, vec3(0.6, 0.95, 0.7)).metal(1.3, 80.0, 0.55);
        s.a = 0.55;
        if ((q.x * 0.5).fract() - 0.5).abs() < 0.06 {
            s.a = 0.9;
            s.emit = vec3(0.3, 0.8, 0.3) * 0.4;
        }
        out = Some(s);
    }
    // abdomen with stripes
    let ab = ellipse(p, v(0.0, -10.0), v(6.5, 12.0));
    if ab < 0.0 {
        let band = ((p.y + 30.0) / 5.0).fract() < 0.5;
        let col = if band { yel } else { vec3(0.06, 0.07, 0.05) };
        let mut s = chitin(col, p, 3.0 + bevel(ab, 6.0) * 6.0, 21);
        s.spec = 1.2;
        out = Some(s);
    }
    let sting = poly(p, &[v(-2.0, -20.0), v(2.0, -20.0), v(0.0, -29.0)]);
    if sting < 0.0 {
        out = Some(Surf::new(3.0, vec3(0.3, 1.0, 0.3)).glow(vec3(0.4, 1.4, 0.3)));
    }
    let th = ellipse(p, v(0.0, 5.0), v(6.0, 6.5));
    if th < 0.0 {
        out = Some(chitin(yel * 0.7, p, 6.0 + bevel(th, 5.0) * 5.0, 23));
    }
    let hd = circle(p, v(0.0, 14.0), 5.0);
    if hd < 0.0 {
        out = Some(chitin(vec3(0.1, 0.12, 0.06), p, 7.0 + bevel(hd, 4.0) * 3.0, 29));
    }
    let ey = ellipse(ax, v(3.0, 15.0), v(2.0, 2.8));
    if ey < 0.0 {
        out = Some(Surf::new(11.0, vec3(0.2, 0.6, 0.1)).metal(1.5, 90.0, 0.4).glow(vec3(0.5, 1.3, 0.2)));
    }
    let md = capsule(ax, v(2.0, 18.0), v(5.0, 23.0), 1.1);
    if md < 0.0 {
        out = Some(Surf::new(5.0, DARK * 3.0).metal(1.0, 60.0, 0.3));
    }
    out
}

/// Warden: armoured beetle, two hits. Faces down. Extent 32.
fn warden(p: Vec2, flap: f32, damaged: bool) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let plate = vec3(0.36, 0.2, 0.78);
    let gold = vec3(1.0, 0.75, 0.3);
    let mut out = None;
    // legs
    for i in 0..3 {
        let y = -8.0 + i as f32 * 8.0;
        let l = capsule(ax, v(14.0, y), v(25.0 + flap * 2.0, y + 6.0 - i as f32 * 3.0), 1.6);
        if l < 0.0 {
            out = Some(Surf::new(2.0, DARK * 2.0).metal(0.9, 50.0, 0.3));
        }
    }
    // horns
    let horn = capsule(ax, v(6.0, 12.0), v(12.0, 27.0), 2.2);
    if horn < 0.0 {
        out = Some(Surf::new(5.0 + bevel(horn, 2.2) * 2.0, gold * 0.8).metal(1.2, 70.0, 0.5));
    }
    // carapace (two elytra)
    let car = ellipse(p, v(0.0, -3.0), v(19.0, 21.0));
    if car < 0.0 {
        let mut h = 4.0 + bevel(car, 10.0) * 10.0;
        let mut col = plate * (0.7 + 0.5 * fbm(p * 0.2, 4, 41));
        let mut emit = Vec3::ZERO;
        let mut env = 0.4;
        if -car < 2.2 {
            col = gold;
            env = 0.6;
        }
        if p.x.abs() < 0.8 {
            h -= 1.5;
            col *= 0.3;
        }
        // embossed ridges
        let ridge = ((ax.x - 6.0) - (p.y + 3.0) * 0.15).abs();
        if ridge < 0.7 {
            h += 0.7;
            col *= 1.25;
        }
        if damaged {
            let c = fbm(p * 0.16 + v(4.0, 2.0), 5, 77);
            if (c - 0.5).abs() < 0.03 {
                h -= 1.2;
                col = vec3(0.3, 0.05, 0.0);
                emit = vec3(1.6, 0.55, 0.1);
            }
            col *= 0.75;
        }
        out = Some(Surf::new(h, col).metal(1.1, 60.0, env).glow(emit));
    }
    // pronotum
    let pr = ellipse(p, v(0.0, 16.0), v(10.0, 6.0));
    if pr < 0.0 {
        out = Some(Surf::new(12.0 + bevel(pr, 4.0) * 3.0, plate * 0.6).metal(1.2, 70.0, 0.45));
    }
    // central gem
    let gem = circle(p, v(0.0, 16.0), 3.2);
    if gem < 0.0 {
        let c = if damaged { vec3(1.6, 0.4, 0.1) } else { vec3(0.6, 0.9, 1.6) };
        out = Some(Surf::new(16.0 + bevel(gem, 3.2) * 2.0, c * 0.3).metal(2.0, 120.0, 0.5).glow(c * 0.8));
    }
    out
}

/// Saucer: chrome raider crossing the top. Extent 48.
fn saucer(p: Vec2) -> Option<Surf> {
    let mut out = None;
    let hull = ellipse(p, v(0.0, 4.0), v(44.0, 13.0));
    if hull < 0.0 {
        let mut h = bevel(hull, 9.0) * 9.0;
        let mut col = TITANIUM * (0.8 + 0.2 * fbm(p * 0.2, 3, 9));
        groove(&mut h, &mut col, ellipse(p, v(0.0, 4.0), v(30.0, 8.5)), 0.6);
        let mut s = Surf::new(h, col).metal(1.0, 70.0, 0.55);
        // light ring
        let a = (p.y - 4.0).atan2(p.x);
        let ring = ellipse(p, v(0.0, 4.0), v(37.0, 10.5)).abs() < 1.8;
        if ring && ((a / TAU * 12.0).fract() - 0.5).abs() < 0.22 {
            s.emit = vec3(1.5, 0.3, 0.8);
            s.col = vec3(1.0, 0.4, 0.8);
        }
        out = Some(s);
    }
    let dome = ellipse(p, v(0.0, -4.0), v(16.0, 12.0));
    if dome < 0.0 && p.y < 4.0 {
        let mut s = Surf::new(9.0 + bevel(dome, 8.0) * 8.0, vec3(0.25, 0.05, 0.3)).metal(1.6, 110.0, 0.8);
        s.emit = vec3(0.5, 0.1, 0.6) * 0.5;
        out = Some(s);
    }
    out
}

/// Hive Queen: the boss core. Faces down. Extent 96.
fn queen(p: Vec2) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let plate = vec3(0.45, 0.08, 0.3);
    let gold = vec3(1.0, 0.72, 0.3);
    let mut out = None;
    // great wings / fins
    let fin = poly(ax, &[v(20.0, -40.0), v(90.0, -70.0), v(80.0, -30.0), v(92.0, 10.0), v(40.0, 20.0)]);
    if fin < 0.0 {
        let mut s = Surf::new(bevel(fin, 6.0) * 4.0, vec3(0.3, 0.15, 0.55)).metal(1.2, 70.0, 0.5);
        s.a = 0.85;
        let q = ax - v(20.0, -20.0);
        let ang = q.y.atan2(q.x);
        if ((ang * 9.0).fract() - 0.5).abs() < 0.05 {
            s.emit = vec3(0.9, 0.3, 1.2) * 0.6;
            s.h += 0.5;
        }
        out = Some(s);
    }
    // claws
    let claw = capsule(ax, v(26.0, 30.0), v(40.0, 70.0), 5.0).min(capsule(ax, v(40.0, 70.0), v(30.0, 86.0), 3.5));
    if claw < 0.0 {
        out = Some(Surf::new(6.0 + bevel(claw, 4.0) * 4.0, gold * 0.7).metal(1.3, 70.0, 0.6));
    }
    // body
    let body = ellipse(p, v(0.0, 0.0), v(46.0, 58.0));
    if body < 0.0 {
        let mut h = 8.0 + bevel(body, 18.0) * 16.0;
        let mut col = plate * (0.7 + 0.6 * fbm(p * 0.12, 5, 51));
        let mut env = 0.4;
        // segmented plates
        let seg = ((p.y + 60.0) / 14.0).fract();
        if seg < 0.07 {
            h -= 2.0;
            col *= 0.3;
        }
        if -body < 3.0 {
            col = gold;
            env = 0.7;
        }
        if ((ax.x - 18.0) + p.y * 0.1).abs() < 1.0 {
            h += 1.0;
            col = gold * 0.8;
        }
        out = Some(Surf::new(h, col).metal(1.2, 60.0, env));
    }
    // head crest
    let crest = poly(ax, &[v(0.0, 30.0), v(24.0, 40.0), v(14.0, 66.0), v(0.0, 74.0)]);
    if crest < 0.0 {
        out = Some(Surf::new(20.0 + bevel(crest, 6.0) * 6.0, plate * 0.7).metal(1.3, 70.0, 0.5));
    }
    // core eye
    let eye = circle(p, v(0.0, 6.0), 16.0);
    if eye < 0.0 {
        let r = -eye / 16.0;
        let iris = mix3(vec3(1.8, 0.2, 0.15), vec3(2.0, 1.6, 0.6), r * r);
        let mut s = Surf::new(24.0 + bevel(eye, 16.0) * 8.0, vec3(0.3, 0.0, 0.0)).metal(2.0, 140.0, 0.6);
        s.emit = iris * 0.8;
        if circle(p, v(0.0, 6.0), 5.0) < 0.0 && p.x.abs() < 2.0 {
            s.emit = vec3(0.05, 0.0, 0.0);
        }
        out = Some(s);
    }
    // small eyes
    let se = circle(ax, v(12.0, 58.0), 3.0);
    if se < 0.0 {
        out = Some(Surf::new(28.0, vec3(0.3, 0.0, 0.2)).glow(vec3(1.5, 0.3, 1.0)));
    }
    out
}

/// Armour plate orbiting the queen. Extent 20.
fn armor_plate(p: Vec2) -> Option<Surf> {
    let d = poly(p, &[v(-16.0, -8.0), v(16.0, -8.0), v(11.0, 9.0), v(-11.0, 9.0)]);
    if d < 0.0 {
        let mut h = bevel(d, 5.0) * 5.0;
        let mut col = vec3(0.55, 0.6, 0.7) * (0.8 + 0.3 * fbm(p * 0.3, 4, 61));
        groove(&mut h, &mut col, p.x, 0.5);
        let mut s = Surf::new(h, col).metal(1.0, 60.0, 0.5);
        if p.y > 4.0 && p.x.abs() < 8.0 {
            s.emit = vec3(0.9, 0.2, 0.6);
        }
        return Some(s);
    }
    None
}

/// Turret pod on the queen. Extent 24.
fn pod(p: Vec2) -> Option<Surf> {
    let mut out = None;
    let b = circle(p, Vec2::ZERO, 18.0);
    if b < 0.0 {
        let mut h = bevel(b, 12.0) * 12.0;
        let mut col = vec3(0.3, 0.32, 0.38);
        groove(&mut h, &mut col, circle(p, Vec2::ZERO, 11.0), 0.6);
        out = Some(Surf::new(h, col).metal(1.0, 60.0, 0.5));
    }
    let barrel = capsule(p, v(0.0, 4.0), v(0.0, 22.0), 3.0);
    if barrel < 0.0 {
        let mut s = Surf::new(14.0 + bevel(barrel, 3.0) * 2.0, DARK * 2.0).metal(1.0, 60.0, 0.4);
        if p.y > 18.0 {
            s.emit = vec3(1.4, 0.3, 0.2);
        }
        out = Some(s);
    }
    let lens = circle(p, Vec2::ZERO, 5.0);
    if lens < 0.0 {
        out = Some(Surf::new(16.0, vec3(0.3, 0.0, 0.0)).glow(vec3(1.5, 0.25, 0.2)));
    }
    out
}

/// Neutral glass orb for power-up capsules (tinted at draw time). Extent 24.
fn orb(p: Vec2) -> Option<Surf> {
    let d = circle(p, Vec2::ZERO, 20.0);
    if d < 0.0 {
        let r = -d / 20.0;
        let mut s = Surf::new((1.0 - (1.0 - r) * (1.0 - r)).sqrt() * 18.0, vec3(0.75, 0.75, 0.78)).metal(1.6, 90.0, 0.6);
        s.emit = Vec3::splat(0.25 * (1.0 - r));
        if d > -2.5 {
            s.col = Vec3::splat(1.0);
            s.emit = Vec3::splat(0.4);
        }
        return Some(s);
    }
    None
}


/// Cellular noise: (distance to nearest site, distance to second, id hash of nearest, nearest site).
fn voronoi(p: Vec2, cell: f32, seed: i32) -> (f32, f32, f32, Vec2) {
    let q = p / cell;
    let base = q.floor();
    let (mut d1, mut d2, mut id, mut site) = (f32::MAX, f32::MAX, 0.0, Vec2::ZERO);
    for j in -1..=1 {
        for i in -1..=1 {
            let c = base + v(i as f32, j as f32);
            let (cx, cy) = (c.x as i32, c.y as i32);
            let s = c + v(0.15 + 0.7 * hash(cx, cy, seed), 0.15 + 0.7 * hash(cx, cy, seed + 1));
            let d = (s - q).length();
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = hash(cx, cy, seed + 2);
                site = s * cell;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1 * cell, d2 * cell, id, site)
}

/// Siege bastion. Design space 80x50 units, centred: armoured hull of bevelled
/// tiles with rivets and seams, a polished trim, hex-latticed windows over a
/// glowing crystal core, hazard-striped feet and beacon lights.
fn bunker(p: Vec2) -> Option<Surf> {
    let outer = poly(p, &[
        v(-40.0, -6.0), v(-34.0, -18.0), v(-22.0, -25.0), v(22.0, -25.0), v(34.0, -18.0), v(40.0, -6.0),
        v(40.0, 25.0), v(16.0, 25.0), v(16.0, 13.0), v(11.0, 6.0), v(0.0, 3.5), v(-11.0, 6.0), v(-16.0, 13.0),
        v(-16.0, 25.0), v(-40.0, 25.0),
    ]);
    if outer >= 0.0 {
        return None;
    }
    let ax = v(p.x.abs(), p.y);
    let wear = 0.82 + 0.25 * fbm(p * 0.35, 5, 431);
    let scratches = (fbm(v(p.x * 0.08, p.y * 1.4), 3, 433) - 0.5).abs() < 0.012;

    // polished trim band around the silhouette
    if -outer < 2.6 {
        let mut col = vec3(0.78, 0.8, 0.88) * (0.9 + 0.1 * wear);
        if -outer < 0.9 {
            col *= 0.55;
        }
        return Some(Surf::new(3.0 + bevel(outer, 2.6) * 2.5, col).metal(1.3, 80.0, 0.55));
    }

    // beacon lights along the top
    for bx in [-24.0f32, -8.0, 8.0, 24.0] {
        let d = circle(p, v(bx, -21.0), 1.6);
        if d < 0.0 {
            return Some(Surf::new(6.5, vec3(1.0, 0.3, 0.5)).glow(vec3(1.8, 0.35, 0.7)));
        }
        if d < 0.9 {
            return Some(Surf::new(5.0, DARK * 2.0).metal(1.0, 60.0, 0.3));
        }
    }

    // hex-lattice crystal window across the upper body
    let win = poly(p, &[v(-28.0, -14.0), v(28.0, -14.0), v(31.0, -2.0), v(-31.0, -2.0)]);
    if win < 0.0 {
        let q = p * 0.42;
        let rr = v(1.0, 1.732);
        let hh = rr * 0.5;
        let m = |a: Vec2| v(a.x.rem_euclid(rr.x), a.y.rem_euclid(rr.y)) - hh;
        let (ga, gb) = (m(q), m(q - hh));
        let g = if ga.length() < gb.length() { ga } else { gb };
        let hd = 0.5 - (g.x.abs() * 0.5 + g.y.abs() * 0.866).max(g.x.abs());
        if hd < 0.08 || -win < 1.2 {
            // lattice struts
            let col = vec3(0.55, 0.6, 0.72) * wear;
            return Some(Surf::new(4.5 + (hd * 6.0).min(0.5), col).metal(1.1, 70.0, 0.4));
        }
        let (d1, d2, id, site) = voronoi(p, 3.2, 409);
        let tilt = v(hash((id * 1e4) as i32, 3, 7) - 0.5, hash((id * 1e4) as i32, 5, 9) - 0.5) * 0.8;
        let mut h = 2.0 + (p - site).dot(tilt) + id;
        let core = fbm(p * 0.11 + v(2.0, 7.0), 4, 413);
        let hue = mix3(vec3(0.05, 0.7, 1.0), vec3(0.45, 0.3, 1.0), id);
        let mut col = hue * (0.4 + 0.5 * core);
        let mut emit = hue * (0.35 + 0.8 * smooth(0.45, 0.8, core));
        if d2 - d1 < 0.35 {
            h -= 0.5;
            col *= 0.5;
            emit = vec3(0.6, 1.0, 1.2) * 0.9;
        }
        return Some(Surf::new(h, col).metal(1.6, 110.0, 0.7).glow(emit * 0.8));
    }

    // armour tiles
    let tile = v(8.0, 6.0);
    let cell = v((p.x + 40.0) / tile.x, (p.y + 25.0) / tile.y);
    let row = cell.y.floor();
    let cx = cell.x + if (row as i32) % 2 == 0 { 0.0 } else { 0.5 };
    let f = v(cx.fract(), cell.y.fract());
    let edge = (f.x.min(1.0 - f.x) * tile.x).min(f.y.min(1.0 - f.y) * tile.y);
    let tid = hash(cx.floor() as i32, row as i32, 451);
    let mut h = 3.0 + (edge / 1.6).min(1.0) * 1.6 + (f.x - 0.5) * (tid - 0.5) * 0.8;
    let shade = 0.85 + 0.3 * tid;
    let mut col = vec3(0.5, 0.56, 0.7) * shade * wear;
    let mut emit = Vec3::ZERO;
    let mut env = 0.45;
    if edge < 0.45 {
        h -= 1.0;
        col *= 0.3;
    }
    // rivets in tile corners
    let rc = v((f.x * tile.x).min((1.0 - f.x) * tile.x), (f.y * tile.y).min((1.0 - f.y) * tile.y));
    if (rc - v(1.4, 1.3)).length() < 0.55 {
        h += 0.5;
        col = vec3(0.82, 0.84, 0.9);
        env = 0.6;
    }
    if scratches {
        col *= 1.5;
    }
    // hazard-striped feet
    if p.y > 17.0 && ax.x > 18.0 {
        let stripe = ((p.x * 0.7 + p.y) / 2.6).rem_euclid(2.0) < 1.0;
        col = if stripe { vec3(1.0, 0.68, 0.12) * wear } else { vec3(0.07, 0.07, 0.09) };
        if edge < 0.45 {
            col *= 0.4;
        }
    }
    // status strip under the window
    if (p.y - 2.5).abs() < 0.8 && ax.x < 30.0 {
        let on = ((p.x + 40.0) / 3.0).fract() < 0.6;
        col = if on { vec3(0.2, 0.9, 1.0) } else { vec3(0.05, 0.15, 0.2) };
        emit = if on { vec3(0.15, 0.7, 0.9) } else { Vec3::ZERO };
        h = 3.2;
    }
    Some(Surf::new(h, col).metal(0.9, 50.0, env).glow(emit))
}

// ───────────────────────── the new bosses ─────────────────────────

/// Leviathan: the head. Faces down. Extent 56.
fn levi_head(p: Vec2) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let shell = vec3(0.08, 0.34, 0.36);
    let bone = vec3(0.86, 0.78, 0.60);
    let mut out = None;
    // swept horns
    let horn = poly(ax, &[v(14.0, -22.0), v(50.0, -50.0), v(44.0, -24.0), v(26.0, 4.0)]);
    if horn < 0.0 {
        let mut s = Surf::new(3.0 + bevel(horn, 7.0) * 7.0, bone * 0.55).metal(0.9, 60.0, 0.45);
        if ((ax.x + ax.y * 0.6) * 0.22).fract() < 0.12 {
            s.h -= 0.8;
            s.col *= 0.5;
        }
        out = Some(s);
    }
    // mandibles
    let jaw = capsule(ax, v(20.0, 22.0), v(31.0, 40.0), 5.5).min(capsule(ax, v(31.0, 40.0), v(11.0, 53.0), 3.4));
    if jaw < 0.0 {
        out = Some(Surf::new(7.0 + bevel(jaw, 4.0) * 5.0, bone).metal(1.2, 80.0, 0.55));
    }
    // skull
    let skull = ellipse(p, v(0.0, -4.0), v(33.0, 38.0));
    if skull < 0.0 {
        let mut h = 6.0 + bevel(skull, 22.0) * 20.0;
        let mut col = shell * (0.65 + 0.8 * fbm(p * 0.14, 5, 611));
        let brow = (ax.x * 0.8 + p.y * 0.55 + 4.0).abs();
        groove(&mut h, &mut col, brow, 1.0);
        groove(&mut h, &mut col, (ax.x - 9.0).max(p.y - 0.0), 0.8);
        let mut s = Surf::new(h, col).metal(1.2, 70.0, 0.5);
        if brow > 1.6 && brow < 2.6 && ax.x > 8.0 {
            s.emit = vec3(0.1, 1.2, 0.9);
        }
        if -skull < 2.4 {
            s = Surf::new(h, vec3(0.75, 0.9, 0.9)).metal(1.5, 90.0, 0.8);
        }
        out = Some(s);
    }
    // maw: the weak point
    let maw = circle(p, v(0.0, 14.0), 15.0);
    if maw < 0.0 {
        if maw > -3.0 {
            out = Some(Surf::new(27.0 + bevel(maw, 3.0) * 2.0, bone).metal(1.4, 80.0, 0.7));
        } else {
            let r = -maw / 15.0;
            let mut s = Surf::new(18.0 + r * 10.0, vec3(0.02, 0.1, 0.08)).metal(2.0, 140.0, 0.5);
            let swirl = (p.y - 14.0).atan2(p.x) * 3.0 + r * 9.0;
            s.emit = mix3(vec3(0.1, 1.4, 0.8), vec3(1.6, 2.0, 1.3), r * r) * (0.7 + 0.3 * swirl.sin());
            out = Some(s);
        }
    }
    let eye = ellipse(ax, v(17.0, -8.0), v(6.0, 3.0));
    if eye < 0.0 {
        out = Some(Surf::new(24.0, vec3(0.2, 0.05, 0.0)).glow(vec3(2.0, 0.6, 0.1)));
    }
    out
}

/// Leviathan: one armoured body segment. Extent 32.
fn levi_seg(p: Vec2) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let mut out = None;
    let fin = poly(ax, &[v(16.0, -10.0), v(31.0, -2.0), v(28.0, 12.0), v(15.0, 8.0)]);
    if fin < 0.0 {
        out = Some(Surf::new(2.0 + bevel(fin, 5.0) * 5.0, vec3(0.7, 0.62, 0.46)).metal(1.1, 70.0, 0.5));
    }
    let b = ellipse(p, Vec2::ZERO, v(22.0, 19.0));
    if b < 0.0 {
        let mut h = 4.0 + bevel(b, 15.0) * 16.0;
        let mut col = vec3(0.07, 0.30, 0.33) * (0.6 + 0.9 * fbm(p * 0.2, 5, 641));
        groove(&mut h, &mut col, (p.y + ax.x * 0.35 - 7.0).abs(), 0.8);
        groove(&mut h, &mut col, (p.y + ax.x * 0.35 + 6.0).abs(), 0.8);
        let mut s = Surf::new(h, col).metal(1.2, 70.0, 0.55);
        if ax.x < 2.6 && p.y.abs() < 12.0 {
            s.h += 1.5;
            s.emit = vec3(0.1, 1.3, 0.9) * (1.0 - ax.x / 2.6);
        }
        if -b < 1.8 {
            s = Surf::new(h, vec3(0.7, 0.88, 0.9)).metal(1.5, 90.0, 0.8);
        }
        out = Some(s);
    }
    out
}

/// The Citadel's hull. Extent 220 x 110.
fn citadel(p: Vec2) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let steel = vec3(0.40, 0.42, 0.47);
    let mut out: Option<Surf> = None;
    let mut slab = |pts: &[Vec2], base: f32, wide: f32, tone: f32, seed: i32| {
        let d = poly(ax, pts);
        if d < 0.0 {
            let mut h = base + bevel(d, wide) * wide;
            let mut col = steel * tone * (0.75 + 0.45 * fbm(p * 0.05, 5, seed));
            // panel plating with raised blocks and lit windows
            let cell = v((ax.x / 13.0).floor(), (p.y / 9.0).floor());
            let r = hash(cell.x as i32, cell.y as i32, seed);
            let q = v((ax.x / 13.0).fract() * 13.0, (p.y / 9.0).fract() * 9.0);
            let edge = q.x.min(13.0 - q.x).min(q.y).min(9.0 - q.y);
            if d < -wide * 0.8 {
                if edge < 0.7 {
                    h -= 1.2;
                    col *= 0.45;
                } else {
                    h += r * 3.0;
                    col *= 0.85 + r * 0.3;
                }
            }
            let mut s = Surf::new(h, col).metal(0.9, 50.0, 0.5);
            if d < -wide && r > 0.72 && (q.y - 4.5).abs() < 0.9 && (q.x * 0.5).fract() < 0.6 && edge > 1.5 {
                s.emit = vec3(1.7, 0.95, 0.35);
            }
            if d > -1.6 {
                s = Surf::new(h, vec3(0.9, 0.72, 0.42)).metal(1.5, 90.0, 0.8);
            }
            out = Some(s);
        }
    };
    slab(&[v(60.0, -58.0), v(168.0, -44.0), v(216.0, -8.0), v(206.0, 34.0), v(150.0, 46.0), v(60.0, 40.0)], 2.0, 8.0, 0.7, 701);
    slab(&[v(0.0, -96.0), v(38.0, -88.0), v(92.0, -40.0), v(100.0, 28.0), v(66.0, 62.0), v(0.0, 66.0)], 12.0, 10.0, 0.95, 731);
    slab(&[v(0.0, -80.0), v(20.0, -74.0), v(34.0, -34.0), v(30.0, -6.0), v(0.0, 0.0)], 26.0, 8.0, 1.15, 761);
    // engine banks along the back edge
    for x in [70.0, 100.0, 130.0] {
        let e = ellipse(ax, v(x, -52.0 + (x - 70.0) * 0.10), v(11.0, 6.0));
        if e < 0.0 {
            out = Some(Surf::new(14.0, vec3(0.1, 0.06, 0.03)).glow(vec3(2.0, 0.8, 0.25) * (-e / 6.0).min(1.0)));
        }
    }
    // beam ports
    for x in [58.0, 138.0] {
        let e = circle(ax, v(x, 46.0), 13.0);
        if e < 0.0 {
            let mut s = Surf::new(24.0 + bevel(e, 5.0) * 4.0, vec3(0.62, 0.64, 0.7)).metal(1.3, 80.0, 0.7);
            if e < -6.0 {
                s = Surf::new(18.0, vec3(0.2, 0.05, 0.02)).glow(vec3(2.0, 0.5, 0.15));
            }
            out = Some(s);
        }
    }
    // core well
    let c = circle(p, v(0.0, 36.0), 34.0);
    if c < 0.0 {
        let mut s = Surf::new(28.0 + bevel(c, 5.0) * 5.0, vec3(0.9, 0.7, 0.38)).metal(1.5, 90.0, 0.8);
        if c < -7.0 {
            let r = ((-c - 7.0) / 27.0).min(1.0);
            s = Surf::new(14.0 + r * 12.0, vec3(0.25, 0.04, 0.02)).metal(2.0, 140.0, 0.5);
            s.emit = mix3(vec3(1.2, 0.18, 0.06), vec3(2.0, 1.7, 1.0), r * r);
        }
        out = Some(s);
    }
    out
}

/// One blast door of the Citadel's core (the other is this one turned round). Extent 34.
fn shutter(p: Vec2) -> Option<Surf> {
    let tooth = ((p.y * 0.12).fract() - 0.5).abs() * 5.0 - 1.2;
    let d = circle(p, Vec2::ZERO, 29.0).max(tooth - p.x);
    if d < 0.0 {
        let mut h = bevel(d, 5.0) * 7.0;
        let stripe = ((p.x + p.y) * 0.075).rem_euclid(1.0) < 0.5;
        let band = (p.length() - 23.0).abs() < 3.0;
        let mut col = if band && stripe { vec3(0.95, 0.62, 0.12) } else { vec3(0.30, 0.32, 0.37) };
        col *= 0.75 + 0.4 * fbm(p * 0.2, 4, 791);
        groove(&mut h, &mut col, (p.length() - 18.0).abs(), 0.7);
        return Some(Surf::new(h, col).metal(1.1, 60.0, 0.55));
    }
    None
}

/// The Citadel's twin gun, pointing down. Extent 28.
fn turret(p: Vec2) -> Option<Surf> {
    let ax = v(p.x.abs(), p.y);
    let mut out = None;
    let barrel = capsule(ax, v(6.0, 2.0), v(6.0, 25.0), 3.0);
    if barrel < 0.0 {
        let mut s = Surf::new(9.0 + bevel(barrel, 3.0) * 4.0, vec3(0.5, 0.52, 0.58)).metal(1.2, 70.0, 0.6);
        if p.y > 22.0 {
            s.emit = vec3(1.6, 0.6, 0.15);
        }
        out = Some(s);
    }
    let b = circle(p, v(0.0, -3.0), 17.0);
    if b < 0.0 {
        let mut h = 5.0 + bevel(b, 12.0) * 14.0;
        let mut col = vec3(0.42, 0.44, 0.5) * (0.8 + 0.4 * fbm(p * 0.2, 4, 811));
        groove(&mut h, &mut col, (b + 5.0).abs(), 0.7);
        let mut s = Surf::new(h, col).metal(1.2, 70.0, 0.6);
        if circle(p, v(0.0, -3.0), 4.0) < 0.0 {
            s.emit = vec3(1.8, 0.5, 0.12);
        }
        out = Some(s);
    }
    out
}

/// One letter of the title in bevelled metal. Extent 32 x 40.
fn letter(c: char, p: Vec2) -> Option<Surf> {
    let u = 9.0;
    let d = crate::font::dist(c, p / u + v(2.0, 3.0)) * u - 6.4;
    if d >= 0.0 {
        return None;
    }
    let t = ((p.y + 32.0) / 64.0).clamp(0.0, 1.0);
    let mut h = bevel(d, 4.6) * 9.0;
    let brushed = 0.9 + 0.16 * vnoise(v(p.x * 0.25, p.y * 3.0), 41);
    let mut s = Surf::new(h, mix3(vec3(0.86, 0.90, 0.98), vec3(0.40, 0.46, 0.62), t) * brushed).metal(1.4, 120.0, 0.95);
    if d > -4.6 {
        s.col = vec3(0.93, 0.95, 1.0);
    }
    // a lit channel runs down the middle of every stroke
    if d < -5.3 {
        h -= 1.6;
        s.h = h;
        s.emit = mix3(vec3(0.25, 1.1, 1.9), vec3(1.7, 0.35, 1.3), t);
    }
    Some(s)
}

// ───────────────────────── skies ─────────────────────────

pub struct Sector {
    pub name: &'static str,
    pub env: Env,
    pub air: Vec3, // atmosphere / accent
    pub ring: f32,
    pub spin: f32,
}

pub const SECTORS: [Sector; 4] = [
    Sector {
        name: "VIOLET DRIFT",
        env: Env { key: Vec3::new(1.0, 0.94, 0.90), sky: Vec3::new(0.34, 0.42, 0.78), ground: Vec3::new(0.48, 0.16, 0.42) },
        air: Vec3::new(0.55, 0.50, 1.0),
        ring: 0.0,
        spin: 0.012,
    },
    Sector {
        name: "FROST REACH",
        env: Env { key: Vec3::new(0.92, 0.98, 1.05), sky: Vec3::new(0.30, 0.58, 0.80), ground: Vec3::new(0.12, 0.24, 0.46) },
        air: Vec3::new(0.40, 0.80, 1.0),
        ring: 1.0,
        spin: 0.016,
    },
    Sector {
        name: "EMBER FORGE",
        env: Env { key: Vec3::new(1.08, 0.88, 0.72), sky: Vec3::new(0.46, 0.34, 0.46), ground: Vec3::new(0.66, 0.22, 0.08) },
        air: Vec3::new(1.0, 0.45, 0.20),
        ring: 0.0,
        spin: 0.010,
    },
    Sector {
        name: "EMERALD VEIL",
        env: Env { key: Vec3::new(1.0, 1.0, 0.88), sky: Vec3::new(0.26, 0.58, 0.60), ground: Vec3::new(0.10, 0.36, 0.26) },
        air: Vec3::new(0.35, 1.0, 0.75),
        ring: 0.0,
        spin: 0.014,
    },
];

fn paint_img(w: u16, h: u16, f: impl Fn(Vec2) -> Vec4) -> Image {
    let mut img = Image::gen_image_color(w, h, Color::new(0.0, 0.0, 0.0, 0.0));
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let p = v((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, (y as f32 + 0.5) / h as f32 * 2.0 - 1.0);
            let c = f(p);
            img.set_pixel(x, y, Color::new(c.x.clamp(0., 1.), c.y.clamp(0., 1.), c.z.clamp(0., 1.), c.w.clamp(0., 1.)));
        }
    }
    img
}

/// Deep-sky backdrop, seamless vertically, dithered so the dark ramps don't band.
fn nebula(k: usize) -> Image {
    let pal = [
        [vec3(0.030, 0.014, 0.075), vec3(0.36, 0.07, 0.40), vec3(0.12, 0.40, 0.78)],
        [vec3(0.010, 0.026, 0.066), vec3(0.05, 0.26, 0.46), vec3(0.52, 0.80, 0.95)],
        [vec3(0.045, 0.012, 0.016), vec3(0.50, 0.13, 0.04), vec3(1.00, 0.62, 0.22)],
        [vec3(0.008, 0.032, 0.036), vec3(0.03, 0.30, 0.25), vec3(0.55, 0.85, 0.42)],
    ][k];
    let sd = 101 + k as i32 * 57;
    paint_img(512, 1024, |p| {
        let q = v((p.x + 1.0) * 2.2, (p.y + 1.0) * 4.4);
        let t = (p.y + 1.0) / 2.0;
        let n = |o: f32| {
            let warp = v(fbm(q + v(3.0, o), 3, sd + 7), fbm(q + v(9.0, o), 3, sd + 9)) * 1.5;
            v(fbm(q + warp + v(0.0, o), 6, sd), fbm(q * 1.9 + warp + v(5.0, o * 1.9), 5, sd + 31))
        };
        let w = smooth(0.0, 1.0, t);
        let m = n(0.0) * (1.0 - w) + n(-8.8) * w;
        let gas = smooth(0.42, 0.86, m.x);
        let lane = smooth(0.62, 0.40, m.y);
        let hot = smooth(0.60, 0.92, m.x * 0.6 + m.y * 0.55);
        let c = pal[0] + pal[1] * gas * (0.35 + 0.9 * m.y) * (1.0 - lane * 0.75) + pal[2] * hot * hot * 0.55;
        let dither = (hash((p.x * 9000.0) as i32, (p.y * 9000.0) as i32, 5) - 0.5) / 160.0;
        (c + Vec3::splat(dither)).extend(1.0)
    })
}

/// Planet surface wrapped round a sphere. Alpha is light the ground gives off itself.
fn planet_map(k: usize) -> Image {
    let n3 = |d: Vec3, f: f32, o: i32, s: i32| {
        let d = d * f + Vec3::splat(11.0);
        (fbm(v(d.x, d.y), o, s) + fbm(v(d.y + 3.7, d.z), o, s + 1) + fbm(v(d.z + 1.9, d.x + 8.0), o, s + 2)) / 3.0
    };
    paint_img(768, 384, |p| {
        let (lon, lat) = ((p.x + 1.0) * std::f32::consts::PI, (p.y + 1.0) * std::f32::consts::FRAC_PI_2);
        let d = vec3(lat.sin() * lon.cos(), lat.cos(), lat.sin() * lon.sin());
        match k {
            0 => {
                // gas giant with shearing bands and storms
                let w = n3(d * vec3(1.0, 2.2, 1.0), 2.6, 5, 201);
                let band = ((d.y * 13.0 + (w - 0.5) * 9.0).sin() * 0.5 + 0.5) * 0.65 + n3(d * vec3(1.0, 4.0, 1.0), 5.0, 4, 211) * 0.4;
                let c = mix3(vec3(0.42, 0.18, 0.46), vec3(0.98, 0.66, 0.50), band);
                mix3(c, vec3(0.20, 0.13, 0.42), smooth(0.62, 0.92, band)).extend(0.0)
            }
            1 => {
                // ice world: blue rifts between bright sheets
                let a = n3(d, 2.4, 6, 231);
                let rift = 1.0 - smooth(0.0, 0.045, (n3(d, 3.6, 5, 241) - 0.5).abs());
                let c = mix3(vec3(0.34, 0.52, 0.70), vec3(0.94, 0.98, 1.0), smooth(0.36, 0.66, a));
                mix3(c, vec3(0.05, 0.26, 0.46), rift * 0.85).extend(rift * 0.10)
            }
            2 => {
                // volcanic: black crust over glowing seams
                let a = n3(d, 3.0, 6, 261);
                let seam = 1.0 - smooth(0.0, 0.040, (n3(d, 2.8, 6, 271) - 0.5).abs());
                let c = mix3(vec3(0.07, 0.05, 0.06), vec3(0.32, 0.20, 0.17), a);
                mix3(c, vec3(1.0, 0.36, 0.06), seam).extend(seam)
            }
            _ => {
                // living world: oceans, land, cloud and lit coasts
                let a = n3(d, 2.1, 6, 291);
                let land = smooth(0.505, 0.525, a);
                let cloud = smooth(0.54, 0.72, n3(d * vec3(1.0, 1.7, 1.0), 3.6, 6, 301));
                let c = mix3(vec3(0.02, 0.14, 0.24), mix3(vec3(0.07, 0.30, 0.16), vec3(0.46, 0.44, 0.24), smooth(0.54, 0.68, a)), land);
                let lights = land * smooth(0.60, 0.74, n3(d, 14.0, 3, 321)) * (1.0 - cloud);
                mix3(c, vec3(0.92, 0.97, 0.96), cloud * 0.85).extend(lights * 0.8)
            }
        }
    })
}

// ───────────────────────── the forge ─────────────────────────

pub struct Models {
    pub player: Model,
    pub drone: Model,
    pub carrier: Model,
    pub stinger: Model,
    pub warden: Model,
    pub warden_dmg: Model,
    pub saucer: Model,
    pub queen: Model,
    pub plate: Model,
    pub pod: Model,
    pub levi_head: Model,
    pub levi_seg: Model,
    pub citadel: Model,
    pub shutter: Model,
    pub turret: Model,
    pub orb: Model,
    pub ice: Vec<Model>,
    pub rock: Vec<Model>,
    pub logo: Vec<Model>,
    pub hero: Hero,
}

pub struct Art {
    pub m: Models,
    pub r3d: Renderer,
    pub glow: Texture2D,
    pub bolt: Texture2D,
    pub plasma: Texture2D,
    pub smoke: Texture2D,
    pub ring: Texture2D,
    pub spark: Texture2D,
    pub flare: Texture2D,
    pub nebula: Vec<Texture2D>,
    pub planet: Vec<Texture2D>,
    pub bunker: Image,
    pub shield: Texture2D,
    pub additive: Material,
    pub planet_mat: Material,
}

enum Baked {
    Img(Image),
    Mesh(ModelData),
    Hero(HeroData),
}

type Job = Box<dyn FnOnce() -> Baked + Send>;

/// Bakes everything on worker threads while the loading screen runs.
pub struct Forge {
    rx: std::sync::mpsc::Receiver<(usize, Baked)>,
    got: Vec<Option<Baked>>,
    done: usize,
}

pub const TITLE: &str = "STARHIVE";

fn jobs() -> Vec<Job> {
    let mut j: Vec<Job> = vec![];
    // sprites are now geometry: texels, extent, depth, mesh density
    macro_rules! mesh {
        ($w:expr, $h:expr, $ex:expr, $ey:expr, $d:expr, $n:expr, $f:expr) => {
            j.push(Box::new(move || Baked::Mesh(solid($w, $h, $ex, $ey, $d, $n, $f))))
        };
    }
    mesh!(320, 320, 64.0, 64.0, 1.25, 44, |p| player(p, 0.5));
    mesh!(192, 192, 32.0, 32.0, 1.2, 26, |p| drone(p, 0.5, false));
    mesh!(192, 192, 32.0, 32.0, 1.2, 26, |p| drone(p, 0.5, true));
    mesh!(192, 192, 32.0, 32.0, 1.2, 26, |p| stinger(p, 0.5));
    mesh!(192, 192, 32.0, 32.0, 1.2, 26, |p| warden(p, 0.5, false));
    mesh!(192, 192, 32.0, 32.0, 1.2, 26, |p| warden(p, 0.5, true));
    mesh!(256, 256, 48.0, 48.0, 1.2, 32, saucer);
    mesh!(512, 512, 96.0, 96.0, 1.4, 60, queen);
    mesh!(128, 128, 20.0, 20.0, 1.3, 18, armor_plate);
    mesh!(160, 160, 24.0, 24.0, 1.3, 24, pod);
    mesh!(384, 384, 56.0, 56.0, 1.3, 52, levi_head);
    mesh!(224, 224, 32.0, 32.0, 1.3, 30, levi_seg);
    mesh!(1024, 512, 220.0, 110.0, 1.15, 84, citadel);
    mesh!(192, 192, 34.0, 34.0, 1.3, 26, shutter);
    mesh!(192, 192, 28.0, 28.0, 1.3, 26, turret);
    mesh!(128, 128, 24.0, 24.0, 1.0, 22, orb);
    for s in 0..2 {
        j.push(Box::new(move || Baked::Mesh(rock(900 + s * 300, true))));
    }
    for s in 0..3 {
        j.push(Box::new(move || Baked::Mesh(rock(2000 + s * 300, false))));
    }
    for c in TITLE.chars() {
        mesh!(256, 320, 32.0, 40.0, 1.5, 48, move |p| letter(c, p));
    }
    j.push(Box::new(|| Baked::Hero(crate::hero::build())));
    for k in 0..SECTORS.len() {
        j.push(Box::new(move || Baked::Img(nebula(k))));
    }
    for k in 0..SECTORS.len() {
        j.push(Box::new(move || Baked::Img(planet_map(k))));
    }
    j.push(Box::new(|| Baked::Img(bake_img(400, 250, 40.0, 25.0, bunker))));
    j
}

impl Forge {
    pub fn start() -> Forge {
        let list = jobs();
        let n = list.len();
        let (tx, rx) = std::sync::mpsc::channel();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(list.into_iter().enumerate().collect::<std::collections::VecDeque<_>>()));
        let cores = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
        for _ in 0..cores.saturating_sub(1).clamp(2, 12) {
            let (tx, queue) = (tx.clone(), queue.clone());
            std::thread::spawn(move || loop {
                let next = queue.lock().unwrap().pop_front();
                let Some((i, job)) = next else { return };
                if tx.send((i, job())).is_err() {
                    return;
                }
            });
        }
        Forge { rx, got: (0..n).map(|_| None).collect(), done: 0 }
    }

    /// Collect what has finished; returns progress 0..=1.
    pub fn poll(&mut self) -> f32 {
        while let Ok((i, b)) = self.rx.try_recv() {
            self.got[i] = Some(b);
            self.done += 1;
        }
        self.done as f32 / self.got.len() as f32
    }

    pub fn finish(self) -> Art {
        let mut it = self.got.into_iter().map(|b| b.expect("asset baked"));
        let mut mesh = || match it.next() {
            Some(Baked::Mesh(d)) => Renderer::upload(&d),
            _ => unreachable!("forge order"),
        };
        let m = Models {
            player: mesh(),
            drone: mesh(),
            carrier: mesh(),
            stinger: mesh(),
            warden: mesh(),
            warden_dmg: mesh(),
            saucer: mesh(),
            queen: mesh(),
            plate: mesh(),
            pod: mesh(),
            levi_head: mesh(),
            levi_seg: mesh(),
            citadel: mesh(),
            shutter: mesh(),
            turret: mesh(),
            orb: mesh(),
            ice: (0..2).map(|_| mesh()).collect(),
            rock: (0..3).map(|_| mesh()).collect(),
            logo: TITLE.chars().map(|_| mesh()).collect(),
            hero: match it.next() {
                Some(Baked::Hero(d)) => Hero::upload(&d),
                _ => unreachable!("forge order"),
            },
        };
        let mut img = || match it.next() {
            Some(Baked::Img(i)) => i,
            _ => unreachable!("forge order"),
        };
        let nebula = (0..SECTORS.len()).map(|_| finish(img())).collect();
        let planet = (0..SECTORS.len()).map(|_| finish(img())).collect();
        let bunker = img();
        effects(m, nebula, planet, bunker)
    }
}

fn effects(m: Models, nebula: Vec<Texture2D>, planet: Vec<Texture2D>, bunker: Image) -> Art {
    let glow = paint(128, 128, |p| {
        let r = p.length();
        let a = (1.0 - r).max(0.0).powf(2.2);
        vec4(1.0, 1.0, 1.0, a)
    });
    let bolt = paint(32, 128, |p| {
        let d = vec2(p.x * 3.2, p.y).length();
        let core = (1.0 - vec2(p.x * 7.0, p.y * 1.15).length()).max(0.0);
        let a = (1.0 - d).max(0.0).powf(1.5);
        vec4(0.6 + core, 0.9 + core, 1.0, a)
    });
    let plasma = paint(64, 64, |p| {
        let r = p.length();
        let core = (1.0 - r * 2.2).max(0.0);
        let a = (1.0 - r).max(0.0).powf(1.6);
        vec4(1.0, 0.5 + core, 0.5 + core, a)
    });
    let smoke = paint(128, 128, |p| {
        let r = p.length();
        let n = fbm(p * 3.0 + vec2(10.0, 3.0), 5, 91);
        let a = ((1.0 - r) * 1.4 - (1.0 - n) * 0.9).clamp(0.0, 1.0);
        let c = 0.55 + 0.45 * n;
        vec4(c, c, c, a * a)
    });
    let ring = paint(128, 128, |p| {
        let r = p.length();
        let a = (-((r - 0.85) / 0.07).powi(2)).exp();
        vec4(1.0, 1.0, 1.0, a)
    });
    let spark = paint(16, 64, |p| {
        let a = (1.0 - vec2(p.x * 1.0, p.y).length()).max(0.0).powf(1.3);
        vec4(1.0, 1.0, 1.0, a)
    });
    let flare = paint(128, 128, |p| {
        let r = p.length();
        let rays = (p.x.abs() * 40.0).min(p.y.abs() * 40.0);
        let star = (1.0 - rays).max(0.0) * (1.0 - r).max(0.0);
        let g = (1.0 - r).max(0.0).powf(4.0);
        vec4(1.0, 1.0, 1.0, (star + g).min(1.0))
    });
    // energy shield: hex lattice on a fresnel shell with a specular glint
    let shield = paint(256, 256, |p| {
        let r = p.length();
        if r > 1.0 {
            return vec4(0.0, 0.0, 0.0, 0.0);
        }
        let z = (1.0 - r * r).sqrt();
        // project the lattice onto the sphere so cells bulge in the middle
        let q = p / (0.45 + z * 0.55) * 7.0;
        let rr = v(1.0, 1.732);
        let hh = rr * 0.5;
        let m = |a: Vec2| v(a.x.rem_euclid(rr.x), a.y.rem_euclid(rr.y)) - hh;
        let a = m(q);
        let b = m(q - hh);
        let g = if a.length() < b.length() { a } else { b };
        let hd = 0.5 - (g.x.abs() * 0.5 + g.y.abs() * 0.866).max(g.x.abs());
        let line = (1.0 - hd / 0.06).clamp(0.0, 1.0);
        let fres = (1.0 - z).powf(2.2);
        let glint = (1.0 - (p - v(-0.42, -0.48)).length() / 0.28).max(0.0).powf(2.0);
        let flick = 0.6 + 0.4 * fbm(q * 0.7, 3, 501);
        let alpha = (fres * 0.85 + line * (0.18 + fres * 0.6) * flick + glint * 0.9 + 0.04).min(1.0);
        let c = mix3(vec3(0.45, 0.8, 1.0), vec3(1.0, 1.0, 1.0), (line * 0.5 + glint).min(1.0));
        vec4(c.x, c.y, c.z, alpha * smooth(1.0, 0.97, r))
    });

    let additive = load_material(
        ShaderSource::Glsl { vertex: SPRITE_VS, fragment: SPRITE_FS },
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .expect("additive material");

    let planet_mat = load_material(
        ShaderSource::Glsl { vertex: SPRITE_VS, fragment: PLANET_FS },
        MaterialParams {
            uniforms: vec![
                UniformDesc::new("air", UniformType::Float4),
                UniformDesc::new("spin", UniformType::Float4),
            ],
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::One,
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .expect("planet material");

    Art {
        m,
        r3d: Renderer::new(),
        glow,
        bolt,
        plasma,
        smoke,
        ring,
        spark,
        flare,
        nebula,
        planet,
        bunker,
        shield,
        additive,
        planet_mat,
    }
}

/// A lit, turning sphere with atmosphere and (optionally) rings, drawn on one
/// quad that spans 2.6 planet radii either way.
const PLANET_FS: &str = r#"#version 100
precision highp float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec4 air;   // colour, ring amount
uniform vec4 spin;  // turn, axis tilt, roll, brightness
const float PI = 3.14159265;
vec4 ground(vec3 d) {
    float lat = acos(clamp(d.y, -1.0, 1.0)) / PI;
    float lon = fract(atan(d.z, d.x) / (2.0 * PI) + spin.x);
    return texture2D(Texture, vec2(lon, lat));
}
float bands(float r) {
    float a = smoothstep(1.35, 1.45, r) * (1.0 - smoothstep(2.25, 2.35, r));
    float g = 0.55 + 0.25 * sin(r * 41.0) + 0.20 * sin(r * 97.0 + 1.0);
    return a * g * (1.0 - 0.85 * smoothstep(0.03, 0.0, abs(r - 1.92)));
}
void main() {
    vec2 p = (uv * 2.0 - 1.0) * 2.6;
    float cr = cos(spin.z); float sr = sin(spin.z);
    vec2 pr = vec2(p.x * cr + p.y * sr, p.y * cr - p.x * sr);
    vec3 l = normalize(vec3(-0.62, -0.55, 0.52));
    vec3 lr = vec3(l.x * cr + l.y * sr, l.y * cr - l.x * sr, l.z);
    float ct = cos(spin.y); float st = sin(spin.y);
    float r2 = dot(p, p);
    vec3 c = vec3(0.0);
    float a = 0.0;
    // rings: a tilted plane through the centre
    float rz = -pr.y * ct / max(st, 0.05);
    vec3 hit = vec3(pr.x, pr.y, rz);
    float rr = length(hit);
    float ring = air.a * bands(rr);
    float along = dot(hit, lr);
    float shade = along < 0.0 ? mix(0.10, 1.0, smoothstep(0.90, 1.12, length(hit - lr * along))) : 1.0;
    vec3 rc = mix(air.rgb, vec3(1.0), 0.45) * 0.75 * shade;
    if (r2 < 1.0) {
        float z = sqrt(1.0 - r2);
        vec3 n = vec3(p, z);
        vec3 q = vec3(pr, z);
        vec3 d = vec3(q.x, q.y * ct - q.z * st, q.y * st + q.z * ct);
        vec4 g = ground(d);
        // relief from the brightness of the map
        float e = 0.012;
        float gx = dot(ground(normalize(d + vec3(e, 0.0, 0.0))).rgb - g.rgb, vec3(0.33));
        float gy = dot(ground(normalize(d + vec3(0.0, e, 0.0))).rgb - g.rgb, vec3(0.33));
        vec3 nb = normalize(n - vec3(gx, gy, 0.0) * 1.6);
        float nl = dot(nb, l);
        float day = smoothstep(-0.12, 0.35, dot(n, l));
        // shadow the rings throw on the ground
        float t = -dot(q, vec3(0.0, ct, st)) / (dot(lr, vec3(0.0, ct, st)) + 0.0001);
        float rs = t > 0.0 ? air.a * bands(length(q + lr * t)) : 0.0;
        c = g.rgb * (max(nl, 0.0) * 1.25 * (1.0 - rs * 0.7) + 0.02);
        c += g.rgb * g.a * (1.6 - day * 0.9);
        float rim = pow(1.0 - z, 2.6);
        c += air.rgb * rim * (day * 0.80 + 0.04);
        c += vec3(1.0, 0.85, 0.65) * pow(rim, 1.5) * smoothstep(0.0, 0.25, day) * (1.0 - day) * 0.5;
        a = smoothstep(1.0, 0.985, r2);
        c *= a;
    }
    // air glowing past the edge
    float out1 = sqrt(r2);
    if (out1 > 0.985) {
        float h = exp(-(out1 - 1.0) * 13.0) * (0.25 + 0.75 * smoothstep(-0.4, 0.8, dot(p / out1, l.xy) * 1.2));
        c += air.rgb * h * 0.55;
    }
    if (r2 >= 1.0 || rz > 0.0) {
        c = mix(c, rc, ring * 0.85);
        a = max(a, ring * 0.85);
    }
    gl_FragColor = vec4(c * spin.w, a) * color.a;
}
"#;

pub const SPRITE_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
    color = color0 / 255.0;
}
"#;

const SPRITE_FS: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}
"#;

// ───────────────────────── draw helpers ─────────────────────────

/// Draw a sprite centred on `pos`, `size` virtual pixels square, rotated by `rot`.
pub fn spr(t: &Texture2D, pos: Vec2, size: f32, rot: f32, c: Color) {
    spr_wh(t, pos, vec2(size, size), rot, c);
}

type Queued = (Texture2D, Vec2, Vec2, f32, Color);
thread_local! {
    /// Sprites waiting to be drawn, while [`batch`] is running.
    static QUEUE: std::cell::RefCell<Option<Vec<Queued>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` and draw its sprites grouped by texture, so a crowd costs a handful of draw
/// calls and not hundreds. Only for additive light, where the order makes no difference.
pub fn batch(f: impl FnOnce()) {
    QUEUE.with(|q| *q.borrow_mut() = Some(Vec::with_capacity(512)));
    f();
    let mut list = QUEUE.with(|q| q.borrow_mut().take()).unwrap_or_default();
    let mut seen = vec![];
    for s in &list {
        let id = s.0.raw_miniquad_id();
        if !seen.contains(&id) {
            seen.push(id);
        }
    }
    list.sort_by_key(|s| seen.iter().position(|id| *id == s.0.raw_miniquad_id()));
    for (t, pos, size, rot, c) in &list {
        spr_wh(t, *pos, *size, *rot, *c);
    }
}

pub fn spr_wh(t: &Texture2D, pos: Vec2, size: Vec2, rot: f32, c: Color) {
    let queued = QUEUE.with(|q| match q.borrow_mut().as_mut() {
        Some(list) => {
            list.push((t.clone(), pos, size, rot, c));
            true
        }
        None => false,
    });
    if queued {
        return;
    }
    draw_texture_ex(
        t,
        pos.x - size.x / 2.0,
        pos.y - size.y / 2.0,
        c,
        DrawTextureParams { dest_size: Some(size), rotation: rot, ..Default::default() },
    );
}

pub fn angle_down(dir: Vec2) -> f32 {
    // sprites that face +y: rotation that points them along `dir`
    (-dir.x).atan2(dir.y)
}

pub fn angle_up(dir: Vec2) -> f32 {
    dir.x.atan2(-dir.y)
}

#[allow(dead_code)]
pub fn wrap(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a < -PI {
        a += TAU;
    }
    a
}

/// High-resolution player ship for the app icon (packaging aid).
pub fn icon_ship() -> Texture2D {
    bake(512, 64.0, |p| player(p, 0.6))
}
