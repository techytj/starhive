//! The hero ship of the title and intro: a real lofted model, not the in-game sprite
//! grown into 3D. Half of it is built and drawn twice, mirrored. Panel lines, paint and
//! glass are worked out per pixel, so it stays sharp at any size, and it has its own
//! studio lighting with soft shadows and reflections.

use crate::r3d::{Env, CAM_D};
use macroquad::miniquad::*;
use macroquad::prelude::{get_internal_gl, vec2, vec3, vec4, Mat4, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

// materials, matched in the fragment shader
const PAINT: f32 = 0.0;
const WING: f32 = 1.0;
const METAL: f32 = 2.0;
const GLASS: f32 = 3.0;
const DARK: f32 = 4.0;
const LAMP: f32 = 5.0;
const NOZZLE: f32 = 6.0;
const DUCT: f32 = 7.0;
const POD: f32 = 8.0;

/// Where the engines sit (x is mirrored), and where their nozzles end.
pub const ENGINE: Vec3 = vec3(11.6, 48.6, -1.9);

#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    pos: [f32; 3],
    nor: [f32; 3],
    st: [f32; 2],
    mat: [f32; 2], // material, ambient occlusion
}

pub struct HeroData {
    verts: Vec<Vert>,
    idx: Vec<u16>,
}

/// Smooth curve through (x, value) keys.
fn curve(keys: &[(f32, f32)], x: f32) -> f32 {
    let n = keys.len();
    if x <= keys[0].0 {
        return keys[0].1;
    }
    if x >= keys[n - 1].0 {
        return keys[n - 1].1;
    }
    let i = keys.windows(2).position(|w| x <= w[1].0).unwrap_or(n - 2);
    let slope = |k: usize| {
        let (a, b) = (k.saturating_sub(1), (k + 1).min(n - 1));
        (keys[b].1 - keys[a].1) / (keys[b].0 - keys[a].0)
    };
    let (a, b) = (keys[i], keys[i + 1]);
    let h = b.0 - a.0;
    let t = (x - a.0) / h;
    let (t2, t3) = (t * t, t * t * t);
    a.1 * (2.0 * t3 - 3.0 * t2 + 1.0) + b.1 * (3.0 * t2 - 2.0 * t3) + slope(i) * h * (t3 - 2.0 * t2 + t) + slope(i + 1) * h * (t3 - t2)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Point on a rounded section: `n` = 2 is an ellipse, more is boxier, less is sharper.
fn section(a: f32, n: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(c.abs().powf(2.0 / n) * c.signum(), s.abs().powf(2.0 / n) * s.signum())
}

#[derive(Default)]
struct Build {
    verts: Vec<Vert>,
    idx: Vec<u16>,
}

impl Build {
    /// A grid over `f(u, v)`, with normals turned to agree with `out`.
    fn patch(&mut self, nu: usize, nv: usize, mat: f32, f: impl Fn(f32, f32) -> Vec3, st: impl Fn(f32, f32) -> Vec2, out: impl Fn(Vec3) -> Vec3) {
        let base = self.verts.len();
        let e = 0.0015;
        for j in 0..=nv {
            for i in 0..=nu {
                let (u, v) = (i as f32 / nu as f32, j as f32 / nv as f32);
                let p = f(u, v);
                let (cu, cv) = (u.clamp(2.0 * e, 1.0 - 2.0 * e), v.clamp(2.0 * e, 1.0 - 2.0 * e));
                let tu = f(cu + e, cv) - f(cu - e, cv);
                let tv = f(cu, cv + e) - f(cu, cv - e);
                let o = out(p);
                let mut n = tu.normalize_or_zero().cross(tv.normalize_or_zero()).normalize_or_zero();
                if n == Vec3::ZERO {
                    n = o.normalize_or_zero();
                }
                if n.dot(o) < 0.0 {
                    n = -n;
                }
                self.verts.push(Vert { pos: p.to_array(), nor: n.to_array(), st: st(u, v).to_array(), mat: [mat, 1.0] });
            }
        }
        let m = nu + 1;
        for j in 0..nv {
            for i in 0..nu {
                let a = (base + j * m + i) as u16;
                let (b, c, d) = (a + 1, a + m as u16, a + m as u16 + 1);
                self.idx.extend_from_slice(&[a, b, c, c, b, d]);
            }
        }
    }

    /// Something turned on a lathe about an axis along y. Each step of the profile
    /// (y, radius) is its own band, so the edges between them stay crisp.
    fn lathe(&mut self, c: Vec2, seg: usize, mat: f32, inside: bool, prof: &[(f32, f32)]) {
        let len = prof[prof.len() - 1].0 - prof[0].0;
        for w in prof.windows(2) {
            let (a, b) = (w[0], w[1]);
            let flat = (b.1 - a.1) * if inside { -1.0 } else { 1.0 };
            self.patch(
                seg,
                2,
                mat,
                |u, v| {
                    let (s, k) = (u * TAU).sin_cos();
                    let r = mix(a.1, b.1, v);
                    vec3(c.x + k * r, mix(a.0, b.0, v), c.y + s * r)
                },
                |u, v| vec2((mix(a.0, b.0, v) - prof[0].0) / if len.abs() < 0.01 { 1.0 } else { len }, u),
                |p| {
                    let r = vec3(p.x - c.x, 0.0, p.z - c.y).normalize_or_zero() * if inside { -1.0 } else { 1.0 };
                    // a step facing forwards or back has no radial part to go by
                    r * (b.0 - a.0).abs().max(0.02) + vec3(0.0, -flat * (b.0 - a.0 + 0.001).signum(), 0.0)
                },
            );
        }
    }

    /// One straight bay of a wing or fin between two ribs, both skins and the tip.
    fn bay(&mut self, a: Rib, b: Rib, s: (f32, f32), mat: f32, up: Vec3, tip: bool) {
        let skin = |side: f32| {
            move |u: f32, v: f32| {
                // points crowd toward the leading edge, where the curve is tight
                let c = 0.5 - 0.5 * (u * PI).cos();
                let foil = 2.6 * (0.2969 * c.sqrt() - 0.126 * c - 0.3516 * c * c + 0.2843 * c * c * c - 0.1036 * c * c * c * c);
                let le = a.le.lerp(b.le, v);
                let te = a.te.lerp(b.te, v);
                le.lerp(te, c) + up * side * foil * mix(a.th, b.th, v)
            }
        };
        let st = |u: f32, v: f32| vec2(0.5 - 0.5 * (u * PI).cos(), mix(s.0, s.1, v));
        for side in [1.0, -1.0] {
            self.patch(26, 12, mat, skin(side), st, |_| up * side);
        }
        if tip {
            let (t, u0) = (skin(1.0), skin(-1.0));
            self.patch(26, 2, METAL, |u, v| t(u, 1.0).lerp(u0(u, 1.0), v), |u, _| vec2(u, 0.0), |_| b.le - a.le);
        }
    }
}

#[derive(Clone, Copy)]
struct Rib {
    le: Vec3,
    te: Vec3,
    th: f32,
}

fn rib(x: f32, z: f32, le: f32, te: f32, th: f32) -> Rib {
    Rib { le: vec3(x, le, z), te: vec3(x, te, z), th }
}

/// The half with x >= 0. Nose toward -y, top toward +z.
pub fn build() -> HeroData {
    let mut b = Build::default();

    // ── fuselage: a sharp chine splits the upper and lower skins ──
    let wide = |y: f32| curve(&[(-66.0, 0.15), (-60.0, 1.7), (-48.0, 4.0), (-34.0, 6.3), (-18.0, 8.2), (-2.0, 9.4), (14.0, 9.8), (30.0, 8.6), (42.0, 5.6), (49.0, 2.6), (52.0, 0.1)], y);
    let high = |y: f32| curve(&[(-66.0, 0.15), (-60.0, 1.4), (-48.0, 3.3), (-34.0, 5.2), (-18.0, 6.6), (-2.0, 7.4), (14.0, 7.2), (30.0, 5.8), (42.0, 3.6), (49.0, 1.7), (52.0, 0.1)], y);
    let deep = |y: f32| curve(&[(-66.0, 0.15), (-60.0, 1.1), (-48.0, 2.2), (-34.0, 3.4), (-18.0, 4.6), (-2.0, 5.6), (14.0, 5.8), (30.0, 5.0), (42.0, 3.2), (49.0, 1.5), (52.0, 0.1)], y);
    let droop = |y: f32| curve(&[(-66.0, -2.2), (-48.0, -1.2), (-26.0, -0.2), (0.0, 0.0), (52.0, 0.4)], y);
    let along = |u: f32| mix(-66.0, 52.0, u);
    let axis = |p: Vec3| vec3(p.x, 0.0, p.z - droop(p.y));
    b.patch(
        110,
        20,
        PAINT,
        |u, v| {
            let y = along(u);
            let q = section(v * PI / 2.0, 1.86);
            vec3(q.x * wide(y), y, droop(y) + q.y * high(y))
        },
        |_, v| vec2(v, 1.0),
        |p| axis(p) + vec3(0.0, 0.0, 0.01),
    );
    b.patch(
        110,
        14,
        PAINT,
        |u, v| {
            let y = along(u);
            let q = section(v * PI / 2.0, 2.2);
            vec3(q.x * wide(y), y, droop(y) - q.y * deep(y))
        },
        |_, v| vec2(v, -1.0),
        |p| axis(p) - vec3(0.0, 0.0, 0.01),
    );
    // air data probe
    b.lathe(vec2(0.0, -2.2), 8, METAL, false, &[(-77.0, 0.05), (-73.0, 0.22), (-65.0, 0.34)]);

    // ── canopy: a coaming, then the glass ──
    let bubble = |u: f32| {
        // fast rise behind the nose, long fall into the spine
        let k = (u * 0.98 + 0.01).powf(0.78);
        (k * PI).sin().max(0.0).powf(0.62)
    };
    for (y0, y1, w, h, sink, mat) in [(-41.5, -4.0, 5.3, 3.9, 2.0, DARK), (-40.0, -6.5, 4.5, 6.1, 1.9, GLASS)] {
        b.patch(
            60,
            20,
            mat,
            |u, v| {
                let y = mix(y0, y1, u);
                let q = section(v * PI / 2.0, 2.0);
                let k = bubble(u);
                vec3(q.x * w * k, y, droop(y) + high(y) - sink + q.y * h * k)
            },
            |u, v| vec2(u, v),
            |p| vec3(p.x, 0.0, p.z - high(p.y) + sink + 0.01),
        );
    }

    // ── spine, running from the canopy to the tail ──
    b.patch(
        60,
        14,
        DARK,
        |u, v| {
            let y = mix(-12.0, 47.0, u);
            let q = section(v * PI / 2.0, 3.0);
            let k = ((u * 7.0).min(1.0) * ((1.0 - u) * 2.6).min(1.0)).max(0.0).sqrt();
            vec3(q.x * (2.9 - u * 1.1), y, droop(y) + high(y) - 1.4 + q.y * 3.3 * k)
        },
        |u, v| vec2(u, v),
        |p| vec3(p.x, 0.0, p.z - high(p.y) + 1.4),
    );

    // ── engines: raked box intakes that turn round toward the nozzles ──
    let ec = vec2(ENGINE.x, ENGINE.z);
    let shell = |u: f32, a: f32, grow: f32| {
        let q = section(a, mix(5.0, 2.0, (u * 1.5).min(1.0)));
        let w = curve(&[(0.0, 4.3), (0.3, 5.4), (0.7, 6.0), (1.0, 5.3)], u) + grow;
        let h = curve(&[(0.0, 4.0), (0.3, 4.9), (0.7, 5.7), (1.0, 5.3)], u) + grow;
        let rake = (1.0 - u).powi(3);
        vec3(ec.x + q.x * w, mix(-13.0, 41.0, u) - q.y * 5.0 * rake + q.x * 3.4 * rake, ec.y + q.y * h)
    };
    let round = |p: Vec3| vec3(p.x - ec.x, 0.0, p.z - ec.y);
    b.patch(56, 44, POD, |u, v| shell(u, v * TAU, 0.0), |u, v| vec2(u, v), round);
    b.patch(2, 44, METAL, |u, v| shell(0.0, v * TAU, -0.75 * u), |_, v| vec2(0.0, v), |_| vec3(0.0, -1.0, 0.0));
    b.patch(12, 44, DUCT, |u, v| shell(0.0, v * TAU, -0.75 - u * 1.4) + vec3(0.0, u * 17.0, 0.0), |u, v| vec2(u, v), |p| -round(p));
    b.patch(8, 44, DUCT, |u, v| {
        let q = shell(0.0, v * TAU, -2.15);
        vec3(ec.x, 4.0, ec.y).lerp(q + vec3(0.0, 17.0, 0.0), u)
    }, |_, v| vec2(1.0, v), |_| vec3(0.0, -1.0, 0.0));
    // nozzle: collar, petals, lip, and the hot throat inside
    b.lathe(ec, 48, METAL, false, &[(40.4, 5.3), (40.9, 5.75), (42.4, 5.75), (42.8, 5.35)]);
    b.lathe(ec, 48, NOZZLE, false, &[(42.8, 5.35), (45.8, 5.1), (ENGINE.y, 4.3)]);
    b.lathe(ec, 48, METAL, false, &[(ENGINE.y, 4.3), (ENGINE.y + 0.05, 3.85)]);
    b.lathe(ec, 48, LAMP, true, &[(41.5, 2.6), (45.0, 3.5), (ENGINE.y, 3.85)]);
    b.patch(4, 32, LAMP, |u, v| {
        let (s, c) = (v * TAU).sin_cos();
        vec3(ec.x + c * 2.6 * u, 41.5, ec.y + s * 2.6 * u)
    }, |_, _| vec2(-0.4, 0.0), |_| vec3(0.0, 1.0, 0.0));

    // a deck that blends the hull into the engines
    b.patch(
        40,
        18,
        DARK,
        |u, v| {
            let y = mix(-9.0, 43.0, u);
            let q = section(v * PI / 2.0, 3.4);
            let k = ((u * 3.2).min(1.0) * ((1.0 - u) * 4.0).min(1.0)).max(0.0).sqrt();
            vec3(q.x * mix(11.0, 14.0, u.min(0.5) * 2.0), y, -1.0 + q.y * 5.3 * k)
        },
        |u, v| vec2(u, v * 0.4),
        |p| vec3(p.x * 0.3, 0.0, p.z + 1.01),
    );

    // ── wings: strake, inner bay, outer bay, turned-up tip ──
    let up = vec3(0.0, 0.0, 1.0);
    let ribs = [
        rib(5.6, -0.7, -37.0, 37.0, 3.0),
        rib(12.5, -0.9, -13.0, 38.5, 2.9),
        rib(20.0, -1.2, -1.0, 37.0, 2.3),
        rib(43.0, -2.6, 22.5, 36.5, 1.15),
        rib(49.5, 2.2, 32.0, 43.0, 0.8),
    ];
    let span = [0.0, 0.16, 0.33, 0.86, 1.0];
    for i in 0..4 {
        let n = if i == 3 { vec3(-0.59, 0.0, 0.81) } else { up };
        b.bay(ribs[i], ribs[i + 1], (span[i], span[i + 1]), WING, n, i == 3);
    }

    // ── canted tail fins ──
    let lean = vec3(-0.90, 0.0, 0.43);
    let fin = [
        Rib { le: vec3(12.6, 17.0, 3.0), te: vec3(12.6, 41.0, 3.0), th: 1.5 },
        Rib { le: vec3(17.2, 31.0, 13.0), te: vec3(17.2, 46.0, 13.0), th: 1.0 },
        Rib { le: vec3(19.6, 38.5, 18.2), te: vec3(19.6, 49.0, 18.2), th: 0.6 },
    ];
    b.bay(fin[0], fin[1], (2.0, 2.7), WING, lean, false);
    b.bay(fin[1], fin[2], (2.7, 3.0), WING, lean, true);

    // ── wing cannons ──
    let gc = vec2(28.5, -1.9);
    b.lathe(gc, 28, POD, false, &[(2.0, 0.7), (4.0, 1.5), (8.0, 1.95), (20.0, 1.9), (29.0, 0.9), (31.0, 0.2)]);
    b.lathe(gc, 20, METAL, false, &[(-11.0, 0.55), (2.5, 0.65)]);
    b.lathe(gc, 20, DARK, false, &[(-12.6, 0.75), (-12.3, 0.95), (-9.6, 0.95), (-9.3, 0.6)]);
    b.lathe(gc, 20, DARK, false, &[(-3.4, 0.6), (-3.1, 0.95), (-0.8, 0.95), (-0.5, 0.6)]);
    b.lathe(gc, 20, LAMP, true, &[(-12.6, 0.5), (-10.5, 0.3)]);
    b.lathe(gc, 20, DARK, false, &[(-12.6, 0.5), (-12.65, 0.75)]);

    occlude(&mut b);
    HeroData { verts: b.verts, idx: b.idx }
}

/// Bake ambient occlusion: fill a coarse grid with the hull (both halves), then see how
/// much of the sky each vertex can reach.
fn occlude(b: &mut Build) {
    const C: f32 = 1.4;
    const N: [usize; 3] = [80, 96, 32];
    let o = vec3(-56.0, -78.0, -14.0);
    let cell = |p: Vec3| {
        let q = (p - o) / C;
        (q.x >= 0.0 && q.y >= 0.0 && q.z >= 0.0 && (q.x as usize) < N[0] && (q.y as usize) < N[1] && (q.z as usize) < N[2])
            .then(|| (q.z as usize * N[1] + q.y as usize) * N[0] + q.x as usize)
    };
    let mut full = vec![false; N[0] * N[1] * N[2]];
    for t in b.idx.chunks(3) {
        let p = [0, 1, 2].map(|k| Vec3::from_array(b.verts[t[k] as usize].pos));
        let n = ((p[1] - p[0]).length().max((p[2] - p[0]).length()).max((p[2] - p[1]).length()) / (C * 0.7)).ceil() as usize + 1;
        for i in 0..=n {
            for j in 0..=n - i {
                let q = p[0] + (p[1] - p[0]) * (i as f32 / n as f32) + (p[2] - p[0]) * (j as f32 / n as f32);
                for q in [q, vec3(-q.x, q.y, q.z)] {
                    if let Some(c) = cell(q) {
                        full[c] = true;
                    }
                }
            }
        }
    }
    // evenly spread directions over a sphere, folded into each vertex's own hemisphere
    let dirs: Vec<Vec3> = (0..40)
        .map(|i| {
            let z = 1.0 - (i as f32 + 0.5) / 20.0;
            let (s, c) = (i as f32 * 2.399_963).sin_cos();
            let r = (1.0 - z * z).sqrt();
            vec3(r * c, r * s, z)
        })
        .collect();
    for v in &mut b.verts {
        let (p, n) = (Vec3::from_array(v.pos), Vec3::from_array(v.nor));
        let (mut hit, mut sum) = (0.0, 0.0);
        for d in &dirs {
            let d = (*d + n * 1.02).normalize_or_zero();
            let w = d.dot(n).max(0.0);
            sum += w;
            let mut t = 0.0;
            while t < 20.0 {
                if cell(p + n * 2.3 + d * t).is_some_and(|c| full[c]) {
                    hit += w * (1.0 - t / 20.0);
                    break;
                }
                t += 1.1;
            }
        }
        v.mat[1] = 1.0 - hit / sum.max(0.001);
    }
}

// ───────────────────────── drawing ─────────────────────────

#[repr(C)]
struct Uniforms {
    mvp: Mat4,
    model: Mat4,
    eye: Vec4,   // in the ship's own space
    sun: Vec4,   // direction, ship space
    rim: Vec4,   // direction, ship space
    glint: Vec4, // a small moving light, ship space
    key: Vec4,
    sky: Vec4,
    ground: Vec4,
    par: Vec4, // pixel size in ship units, engine power, blink, 0
}

pub struct Hero {
    pipe: Pipeline,
    bind: Bindings,
    count: i32,
}

impl Hero {
    pub fn upload(d: &HeroData) -> Hero {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let u = UniformDesc::new;
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: VS, fragment: FS },
                ShaderMeta {
                    images: vec![],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            u("mvp", UniformType::Mat4),
                            u("model", UniformType::Mat4),
                            u("eye", UniformType::Float4),
                            u("sun", UniformType::Float4),
                            u("rim", UniformType::Float4),
                            u("glint", UniformType::Float4),
                            u("key", UniformType::Float4),
                            u("sky", UniformType::Float4),
                            u("ground", UniformType::Float4),
                            u("par", UniformType::Float4),
                        ],
                    },
                },
            )
            .expect("hero shader");
        let pipe = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("a_pos", VertexFormat::Float3),
                VertexAttribute::new("a_nor", VertexFormat::Float3),
                VertexAttribute::new("a_st", VertexFormat::Float2),
                VertexAttribute::new("a_mat", VertexFormat::Float2),
            ],
            shader,
            PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() },
        );
        let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&d.verts));
        let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&d.idx));
        Hero { pipe, bind: Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: vec![] }, count: d.idx.len() as i32 }
    }

    /// Draw the ship over whatever is in `pass`. `px` is the size of a pixel in game
    /// units, `power` how hard the engines burn (about 1), `glint` a light in the scene.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, pass: RenderPass, cam: Mat4, centre: Vec2, env: &Env, mat: Mat4, glint: Vec3, px: f32, power: f32, blink: f32) {
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        ctx.begin_pass(Some(pass), PassAction::Clear { color: None, depth: Some(1.0), stencil: None });
        ctx.apply_pipeline(&self.pipe);
        ctx.apply_bindings(&self.bind);
        let scale = mat.x_axis.length().max(1e-4);
        // the sector tints the light, but the paint keeps its own colour
        let soft = |c: Vec3, k: f32| (c / c.max_element().max(0.01)).lerp(Vec3::ONE, k);
        for side in [1.0, -1.0] {
            let m = mat * Mat4::from_scale(vec3(side, 1.0, 1.0));
            let inv = m.inverse();
            let dir = |d: Vec3| inv.transform_vector3(d).normalize_or_zero().extend(0.0);
            ctx.apply_uniforms(UniformsSource::table(&Uniforms {
                mvp: cam * m,
                model: m,
                eye: inv.transform_point3(centre.extend(CAM_D)).extend(0.0),
                sun: dir(vec3(0.50, 0.04, 0.86)),
                rim: dir(vec3(-0.76, 0.38, -0.53)),
                glint: inv.transform_point3(glint).extend(0.0),
                key: soft(env.key, 0.65).extend(0.0),
                sky: soft(env.sky, 0.34).extend(0.0),
                ground: soft(env.ground, 0.12).extend(0.0),
                par: vec4(px / scale, power, blink, 0.0),
            }));
            ctx.draw(0, self.count, 1);
        }
        ctx.end_render_pass();
    }
}

const VS: &str = r#"#version 100
attribute vec3 a_pos;
attribute vec3 a_nor;
attribute vec2 a_st;
attribute vec2 a_mat;
varying highp vec3 v_pos;
varying highp vec3 v_nor;
varying highp vec4 v_st;
uniform mat4 mvp;
void main() {
    gl_Position = mvp * vec4(a_pos, 1.0);
    v_pos = a_pos;
    v_nor = a_nor;
    v_st = vec4(a_st, a_mat);
}
"#;

const FS: &str = r#"#version 100
precision highp float;
varying highp vec3 v_pos;
varying highp vec3 v_nor;
varying highp vec4 v_st;
uniform mat4 model;
uniform vec4 eye;
uniform vec4 sun;
uniform vec4 rim;
uniform vec4 glint;
uniform vec4 key;
uniform vec4 sky;
uniform vec4 ground;
uniform vec4 par;

float hash(vec2 p) {
    p = fract(p * vec2(0.1031, 0.1130));
    p += dot(p, p.yx + 33.33);
    return fract((p.x + p.y) * p.x);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float ggx(float nh, float r) {
    float a = r * r;
    a *= a;
    float d = nh * nh * (a - 1.0) + 1.0;
    return a / (3.1416 * d * d + 0.0002);
}
// 1 on a line of half width w, soft over a pixel
float line(float d, float w) {
    float e = par.x * 0.75;
    return (1.0 - smoothstep(w - e * 0.4, w + e, abs(d))) * min(1.0, w * 2.2 / (par.x + 0.001));
}
float band(float x, float a, float b) {
    float e = par.x * 0.7;
    return smoothstep(a - e, a + e, x) * (1.0 - smoothstep(b - e, b + e, x));
}
// how much of a soft ellipsoid stands between p and the light
float shade(vec3 p, vec3 l, vec3 c, vec3 r) {
    vec3 q = (p - c) / r;
    vec3 d = normalize(l / r);
    float b = dot(q, d);
    float h = sqrt(max(dot(q, q) - b * b, 0.0));
    return (1.0 - smoothstep(0.72, 1.12, h)) * smoothstep(0.0, 0.35, -b);
}
// a rectangular studio light seen in direction r
float box(vec3 r, vec3 d, vec3 t, vec2 size, float soft) {
    float a = dot(r, d);
    vec2 q = vec2(dot(r, t), dot(r, cross(d, t))) / max(a, 0.05);
    vec2 m = 1.0 - smoothstep(size - soft, size + soft, abs(q));
    return m.x * m.y * step(0.0, a);
}
// the room it is photographed in: dark, with three lights and the planet below
vec3 studio(vec3 r, float rough) {
    float s = 0.02 + rough * 0.75;
    float up = -r.y;
    vec3 c = mix(ground.rgb * 0.035, sky.rgb * 0.13, smoothstep(-0.8, 0.9, up));
    c += sky.rgb * 0.10 * exp(-abs(up) * (9.0 - rough * 6.0));
    c += key.rgb * 1.50 * box(r, vec3(0.35, -0.78, 0.52), vec3(0.912, 0.409, 0.0), vec2(0.62, 0.24), s) / (1.0 + rough * 1.5);
    c += vec3(0.62, 0.84, 1.0) * 1.25 * box(r, vec3(0.86, -0.10, 0.50), vec3(0.0, 1.0, 0.0), vec2(1.10, 0.085), s) / (1.0 + rough * 4.0);
    c += sky.rgb * 0.95 * box(r, vec3(-0.80, 0.14, 0.58), vec3(0.0, 1.0, 0.0), vec2(0.90, 0.16), s) / (1.0 + rough * 3.0);
    float pl = dot(r, vec3(-0.50, 0.84, 0.21));
    float disc = smoothstep(0.52 - s * 0.6, 0.52 + s * 0.6, pl);
    vec3 world = mix(sky.rgb, vec3(1.0, 0.40, 0.34), 0.55);
    c += world * disc * (0.16 + 0.55 * exp(-(pl - 0.52) * 9.0) / (1.0 + rough * 2.0));
    c += world * 0.30 * exp(-max(0.52 - pl, 0.0) * 7.0) * (1.0 - disc);
    // a soft light low on the right, for the upper deck to catch
    c += key.rgb * 0.90 * box(r, vec3(0.50, 0.80, 0.33), vec3(0.848, -0.530, 0.0), vec2(0.50, 0.13), s) / (1.0 + rough * 2.0);
    return c;
}

void main() {
    vec3 p = v_pos;
    vec3 n = normalize(v_nor);
    vec3 v = normalize(eye.xyz - p);
    float id = floor(v_st.z + 0.5);
    float ao = clamp(v_st.w, 0.0, 1.0);
    float s = v_st.x;
    float t = v_st.y;

    vec3 base = vec3(0.5);
    vec3 glow = vec3(0.0);
    float rough = 0.4;
    float metal = 0.0;
    float coat = 0.0;
    float cut = 0.0;   // panel gaps
    float lip = 0.0;   // the lit edge beside them
    vec3 white = vec3(0.50, 0.52, 0.56);
    vec3 steel = vec3(0.185, 0.200, 0.235);
    vec3 coal = vec3(0.040, 0.044, 0.056);
    vec3 red = vec3(0.46, 0.012, 0.030);
    vec3 cyan = vec3(0.03, 0.42, 1.0);

    if (id < 0.5) {
        // ── fuselage: pearl paint, crimson nose, graphite belly ──
        float top = step(0.0, t);
        float y = p.y;
        base = white;
        float cell = hash(vec2(floor((y + 70.0) / 8.5), floor(s * 3.0) + t * 5.0));
        base *= 0.90 + 0.13 * cell;
        rough = 0.30 + 0.10 * cell;
        coat = 1.0;
        cut += line(y + 51.0, 0.16) + line(y + 44.0, 0.10) + line(y - 1.5, 0.13) + line(y - 20.0, 0.13) + line(y - 35.0, 0.13);
        lip += line(y + 50.6, 0.12) + line(y - 1.9, 0.10) + line(y - 20.4, 0.10) + line(y - 35.4, 0.10);
        float seam = (s - 0.52) * 9.0;
        cut += line(seam, 0.10) * step(-44.0, y) * step(y, 35.0);
        // access hatches
        vec2 h = abs(vec2(p.x - 6.0, y - 10.5)) - vec2(1.5, 3.6);
        cut += line(max(h.x, h.y), 0.09) * top;
        h = abs(vec2(p.x - 3.4, y + 47.4)) - vec2(0.9, 1.5);
        cut += line(max(h.x, h.y), 0.07) * top;
        // nose and flash
        float nose = 1.0 - smoothstep(-51.0 - par.x, -51.0 + par.x, y);
        base = mix(base, red, nose);
        float sweep = y - s * 10.0;
        float flashy = band(sweep, -49.5, -47.6) + band(sweep, -46.6, -46.0);
        base = mix(base, red, flashy * top * (1.0 - nose));
        float belt = band(y + s * 5.0, 7.0, 13.0) * top;
        base = mix(base, coal, belt);
        float wire = band(y + s * 5.0, 9.55, 10.45) * top * step(s, 0.86);
        glow += cyan * wire * 1.9;
        base = mix(base, coal, (1.0 - top) * smoothstep(0.10, 0.12, s) * (1.0 - nose));
        // bare metal tip and collar, a dark tail cone, soot streaming aft
        float tip = 1.0 - smoothstep(-60.2 - par.x, -60.2 + par.x, y);
        float collar = band(y, -51.9, -51.25);
        metal = max(tip, collar);
        base = mix(base, vec3(0.42, 0.43, 0.46), metal);
        coat *= 1.0 - metal;
        base = mix(base, coal * 1.3, smoothstep(37.0 - par.x, 37.0 + par.x, y));
        float soot = noise(vec2(p.x * 2.2, y * 0.16)) * noise(vec2(p.x * 5.0, y * 0.4));
        base *= 1.0 - 0.38 * soot * smoothstep(-20.0, 30.0, y);
        // stencils: small marks beside the hatches
        vec2 q = vec2(p.x - 7.0, y + 14.0);
        float mark = band(q.y, -1.2, 1.2) * step(0.5, fract(q.y * 1.7)) * band(q.x, -0.5, 0.25) + band(y, -30.6, -30.2) * band(p.x, 3.6, 5.4);
        base = mix(base, red, clamp(mark, 0.0, 1.0) * top * 0.9);
    } else if (id < 1.5) {
        // ── wings and fins: s = chord, t = span (fins from 2) ──
        float fin = step(1.5, t);
        float k = fin > 0.5 ? t - 2.0 : t;
        base = coal * 1.25;
        float cell = hash(vec2(floor(k * 11.0), floor(s * 4.0) + fin * 9.0));
        base *= 0.80 + 0.45 * cell;
        rough = 0.36 + 0.14 * cell;
        coat = 0.55;
        float bits = hash(vec2(floor(p.x * 0.55), floor(p.y * 0.42) + 3.0));
        base *= 0.86 + 0.28 * bits;
        base += 0.022 * noise(vec2(p.x * 0.9, p.y * 0.10));
        rough += 0.10 * noise(p.xy * vec2(1.3, 0.25));
        float chord = mix(74.0, 13.0, smoothstep(0.0, 0.9, k));
        if (fin > 0.5) chord = mix(24.0, 11.0, k);
        float sp = fin > 0.5 ? 17.0 : 45.0;
        // leading edge in pearl, control surfaces cut in at the back
        float le = s * chord;
        float edge = 1.0 - smoothstep(1.7 - par.x, 1.7 + par.x, le);
        base = mix(base, white, edge);
        cut += line(le - 1.75, 0.10);
        cut += line((s - 0.76) * chord, 0.15) * step(0.2, k);
        lip += line((s - 0.76) * chord - 0.35, 0.10) * step(0.2, k);
        cut += (line((k - 0.33) * sp, 0.10) + line((k - 0.58) * sp, 0.10) + line((k - 0.86) * sp, 0.12)) * (1.0 - fin);
        cut += line((s - 0.45) * chord, 0.08) * step(0.33, k) * step(k, 0.86) * (1.0 - fin);
        if (fin < 0.5) {
            // crimson tips and a chevron, with the light strip between them
            base = mix(base, red, band(k * sp, 0.865 * sp, 60.0) * (1.0 - edge));
            float w = k * sp + (s - 0.5) * 5.0;
            base = mix(base, white, (band(w, 33.6, 35.0) + band(w, 36.0, 36.6)) * (1.0 - edge));
            float strip = band(le, 2.7, 3.5) * band(k * sp, 0.39 * sp, 0.84 * sp);
            glow += cyan * strip * 2.1;
        } else {
            base = mix(base, white, band(k * sp, 0.0, 0.70 * sp) * (1.0 - edge));
            base = mix(base, red, band(k * sp, 0.72 * sp, 30.0) * (1.0 - edge));
            base = mix(base, coal, band(k * sp, 0.655 * sp, 0.69 * sp) * (1.0 - edge));
            coat = 1.0;
        }
    } else if (id < 2.5) {
        base = vec3(0.56, 0.57, 0.60);
        metal = 1.0;
        rough = 0.26;
    } else if (id < 3.5) {
        // ── canopy: smoked glass with a thin gold coat, and its frames ──
        base = vec3(0.004, 0.007, 0.014);
        rough = 0.045;
        coat = 0.0;
        float frame = line(s - 0.40, 0.013) + line(s - 0.70, 0.010) + (1.0 - smoothstep(0.045, 0.06, t));
        frame = clamp(frame, 0.0, 1.0);
        float inside = pow(max(dot(n, v), 0.0), 3.0);
        glow += vec3(0.03, 0.26, 0.42) * inside * smoothstep(0.42, 0.10, s) * (1.0 - t * 0.6) * (1.0 - frame) * 0.8;
        base = mix(base, coal * 1.6, frame);
        rough = mix(rough, 0.38, frame);
        metal = -1.0 + frame; // glass until framed
    } else if (id < 4.5) {
        base = coal * 1.35 * (0.80 + 0.45 * hash(vec2(floor(p.x * 0.7), floor(p.y * 0.35))));
        rough = 0.40;
        coat = 0.25;
        // cooling slots down the spine
        float slot = step(0.45, t) * band(p.y, 14.0, 27.0) * step(p.x, 1.9) * step(p.z, 40.0);
        cut += slot * (0.5 + 0.5 * sin(p.y * 4.8)) * 0.9;
        cut += (line(p.y - 11.0, 0.10) + line(p.y - 30.0, 0.10));
        glow += vec3(1.0, 0.10, 0.12) * band(p.y, 43.2, 44.6) * step(p.x, 0.8) * step(0.6, t) * par.z * 3.0;
    } else if (id < 5.5) {
        // ── hot throats and muzzles ──
        base = vec3(0.02);
        float hot = 1.0 - clamp(s, 0.0, 1.0);
        glow = mix(vec3(0.05, 0.35, 1.0), vec3(0.75, 0.93, 1.0), hot) * (0.35 + 2.3 * hot * hot) * par.y;
        rough = 0.6;
    } else if (id < 6.5) {
        // ── nozzle petals, blued by heat ──
        float pet = abs(fract(t * 16.0) - 0.5);
        base = mix(vec3(0.44, 0.40, 0.38), vec3(0.24, 0.27, 0.44), smoothstep(0.1, 0.9, s));
        base = mix(base, vec3(0.50, 0.33, 0.20), band(s, 0.30, 0.42) * 0.6);
        metal = 1.0;
        rough = 0.30;
        cut += smoothstep(0.43, 0.48, pet);
        glow += vec3(0.05, 0.30, 0.75) * smoothstep(0.72, 1.0, s) * 0.5 * par.y;
    } else if (id < 7.5) {
        base = coal * 0.8;
        rough = 0.7;
        ao *= 1.0 - 0.95 * s;
    } else {
        // ── engine and cannon pods ──
        float cell = hash(vec2(floor(s * 7.0), floor(t * 8.0)));
        base = steel * (0.86 + 0.28 * cell);
        rough = 0.32 + 0.12 * cell;
        coat = 0.8;
        float y = p.y;
        float front = 1.0 - smoothstep(0.155, 0.155 + par.x * 0.03, s);
        float bits = hash(vec2(floor(p.y * 0.36), floor(t * 26.0)));
        base *= 0.94 + 0.13 * bits;
        base = mix(base, white, front);
        cut += line((s - 0.158) * 54.0, 0.12);
        cut += line(y + 4.0, 0.12) + line(y - 9.0, 0.12) + line(y - 24.0, 0.13);
        lip += line(y - 9.4, 0.10) + line(y - 24.4, 0.10);
        cut += line((fract(t * 4.0 + 0.5) - 0.5) * 9.0, 0.09) * step(-4.0, y);
        float tail = smoothstep(29.0 - par.x, 29.0 + par.x, y);
        base = mix(base, coal * 1.3, tail);
        coat = mix(coat, 0.3, tail);
        base = mix(base, vec3(0.16, 0.09, 0.05), smoothstep(34.0, 41.0, y) * 0.55 * noise(vec2(t * 40.0, y * 0.3)));
        base = mix(base, red, band(y, 26.6, 27.9));
        float gun = step(22.0, p.x);
        base = mix(base, coal * 1.3, gun);
    }

    cut = clamp(cut, 0.0, 1.0);
    lip = clamp(lip, 0.0, 1.0) * (1.0 - cut);
    base *= 1.0 - cut * 0.70;
    coat *= 1.0 - cut;
    rough = mix(rough, 0.75, cut);
    // very slight unevenness, so the reflections aren't computer-perfect
    n = normalize(n + (vec3(sin(p.y * 0.61 + p.z), sin(p.x * 0.83 + 1.0), sin(p.y * 0.47 + p.x * 0.5))) * 0.006);

    float glass = metal < -0.5 ? 1.0 : 0.0;
    metal = max(metal, 0.0);
    float nv = max(dot(n, v), 0.001);
    vec3 f0 = mix(vec3(0.045), base, metal);
    if (glass > 0.5) f0 = vec3(0.10, 0.085, 0.06);
    float edge = pow(1.0 - nv, 5.0);
    vec3 fr = f0 + (max(vec3(1.0 - rough), f0) - f0) * edge;
    vec3 body = base * (1.0 - metal);

    // sunlight, shadowed by the hull and the engines
    vec3 l = sun.xyz;
    float nl = max(dot(n, l), 0.0);
    float dark = shade(p, l, vec3(0.0, -6.0, 0.6), vec3(8.6, 56.0, 7.2));
    dark = max(dark, shade(p, l, vec3(11.6, 14.0, -1.9), vec3(5.2, 27.0, 5.0)));
    dark = max(dark, shade(p, l, vec3(-11.6, 14.0, -1.9), vec3(5.2, 27.0, 5.0)));
    dark = max(dark, 0.8 * shade(p, l, vec3(0.0, -23.0, 7.5), vec3(4.2, 16.0, 4.6)));
    float lit = nl * (1.0 - 0.93 * dark);
    vec3 h = normalize(l + v);
    float nh = max(dot(n, h), 0.0);
    vec3 c = body * key.rgb * lit * 1.55;
    c += key.rgb * min(ggx(nh, rough) * lit * 0.55, 3.0) * fr * 2.4;
    c += key.rgb * min(ggx(nh, 0.13) * lit * 0.06, 2.2) * coat;
    // the planet's light from below and behind
    float rl = max(dot(n, rim.xyz) * 0.9 + 0.1, 0.0);
    vec3 warm = mix(sky.rgb, vec3(1.0, 0.36, 0.42), 0.35);
    c += warm * rl * rl * (body * 1.5 + (0.05 + edge * 0.9) * (0.4 + coat)) * (0.35 + 0.65 * ao) * 1.5;
    // sky fill
    vec3 nw = normalize((model * vec4(n, 0.0)).xyz);
    c += body * mix(ground.rgb * 0.07 + 0.03, sky.rgb * 0.05 + 0.09, 0.5 - 0.5 * nw.y) * ao * ao;
    // a light that travels along the hull
    vec3 g = glint.xyz - p;
    float ga = 1.0 / (1.0 + dot(g, g) * 0.0009);
    g = normalize(g);
    float gl = max(dot(n, g), 0.0) * ga;
    c += (body * 0.5 + fr * ggx(max(dot(n, normalize(g + v)), 0.0), max(rough, 0.18)) * 0.5) * gl * vec3(0.8, 0.92, 1.0);
    // engines and light strips spill onto the hull
    vec3 e = p - vec3(11.6, 51.0, -1.4);
    float near = 1.0 / (1.0 + dot(e, e) * 0.012);
    c += (body + 0.04) * vec3(0.12, 0.45, 1.0) * near * par.y * 0.9 * (0.35 + 0.65 * max(-dot(n, normalize(e)), 0.0));

    // reflections: the surface, then the lacquer over it
    vec3 r = reflect(-v, n);
    vec3 rw = normalize((model * vec4(r, 0.0)).xyz);
    float so = clamp(pow(nv + ao, 1.0 + 6.0 * (1.0 - rough)) - 1.0 + ao, 0.0, 1.0);
    c += studio(rw, rough) * fr * so * (1.0 - 0.7 * cut);
    vec3 lacquer = studio(rw, 0.05);
    c += lacquer * (0.085 + 0.75 * edge) * coat * so;
    if (glass > 0.5) {
        c += studio(rw, 0.02) * mix(vec3(1.0, 0.72, 0.40), vec3(0.55, 0.80, 1.0), clamp(nv * 1.3 - 0.15, 0.0, 1.0)) * (0.55 + edge) * so;
    }
    c += lip * (0.05 + 0.25 * lit) * key.rgb;
    c += glow;

    // the same filmic shoulder as the rest of the scene
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c = clamp(c, 0.0, 1.0);
    c = mix(c, sqrt(c) * 0.9, 0.12);
    gl_FragColor = vec4(c, 1.0);
}"#;
