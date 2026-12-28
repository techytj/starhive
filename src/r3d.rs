//! Real-time 3D for the play-field.
//!
//! Every ship is a solid model grown from the same procedural designs the
//! sprites used: the height field becomes geometry, and colour, object-space
//! normals, roughness, reflectivity and glow become textures. Models are lit
//! per pixel (GGX key light, sky/ground fill, studio reflections, rim, and up
//! to eight moving lights from shots and explosions) through a perspective
//! camera whose z = 0 plane is exactly the 600x800 game plane, so the rules
//! stay flat while everything on screen has depth.

use crate::art::{fbm, mix3, Surf};
use macroquad::miniquad::*;
use macroquad::prelude::{get_internal_gl, vec2, vec3, vec4, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

pub const CAM_D: f32 = 1000.0;
pub const LIGHTS: usize = 8;

#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    pos: [f32; 3],
    uv: [f32; 2],
    side: f32, // +1 front skin, -1 back skin
}

/// CPU-side model, made on a worker thread.
pub struct ModelData {
    verts: Vec<Vert>,
    idx: Vec<u16>,
    w: u32,
    h: u32,
    albedo: Vec<u8>,
    normal: Vec<u8>,
    glow: Vec<u8>,
}

fn b8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Spread edge colours into the empty texels so mipmaps don't pull in black.
fn dilate(px: &mut [u8], solid: &mut [bool], w: usize, h: usize, passes: usize) {
    for _ in 0..passes {
        let src = px.to_vec();
        let was = solid.to_vec();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if was[i] {
                    continue;
                }
                let mut acc = [0u32; 4];
                let mut n = 0;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (qx, qy) = (x as i32 + dx, y as i32 + dy);
                    if qx < 0 || qy < 0 || qx >= w as i32 || qy >= h as i32 {
                        continue;
                    }
                    let j = qy as usize * w + qx as usize;
                    if was[j] {
                        for c in 0..4 {
                            acc[c] += src[j * 4 + c] as u32;
                        }
                        n += 1;
                    }
                }
                if n > 0 {
                    for c in 0..4 {
                        px[i * 4 + c] = (acc[c] / n) as u8;
                    }
                    solid[i] = true;
                }
            }
        }
    }
}

/// Grow a solid model from a design. `w`x`h` texels over [-ex,ex]x[-ey,ey];
/// `depth` scales the height field, `n` is the mesh density.
pub(crate) fn solid(w: u32, h: u32, ex: f32, ey: f32, depth: f32, n: usize, f: impl Fn(Vec2) -> Option<Surf>) -> ModelData {
    let (wu, hu) = (w as usize, h as usize);
    let mut albedo = vec![0u8; wu * hu * 4];
    let mut normal = vec![0u8; wu * hu * 4];
    let mut glow = vec![0u8; wu * hu * 4];
    let mut mask = vec![false; wu * hu];
    let kx = 2.0 * ex / w as f32;
    let ky = 2.0 * ey / h as f32;
    let e = kx * 0.5;
    for y in 0..hu {
        for x in 0..wu {
            let i = (y * wu + x) * 4;
            let (mut col, mut nor, mut em, mut rough, mut env, mut cov) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0, 0.0, 0.0);
            for s in 0..4 {
                let p = vec2(
                    -ex + (x as f32 + 0.25 + 0.5 * (s % 2) as f32) * kx,
                    -ey + (y as f32 + 0.25 + 0.5 * (s / 2) as f32) * ky,
                );
                if let Some(q) = f(p) {
                    // outside the outline the surface rolls away
                    let hh = |r: Vec2| f(r).map(|t| t.h).unwrap_or(q.h - e * 2.5);
                    let gx = (hh(p + vec2(e, 0.0)) - hh(p - vec2(e, 0.0))) / (2.0 * e);
                    let gy = (hh(p + vec2(0.0, e)) - hh(p - vec2(0.0, e))) / (2.0 * e);
                    nor += vec3(-gx, -gy, 1.0).normalize();
                    col += q.col;
                    em += q.emit;
                    rough += (2.0 / (q.shin + 2.0)).powf(0.25);
                    env += (q.env + q.spec * 0.12).min(1.0);
                    cov += 1.0;
                }
            }
            if cov > 0.0 {
                let c = col / cov;
                let m = em / cov;
                let nn = nor.normalize_or_zero();
                mask[y * wu + x] = true;
                albedo[i] = b8(c.x);
                albedo[i + 1] = b8(c.y);
                albedo[i + 2] = b8(c.z);
                albedo[i + 3] = b8(cov / 4.0);
                normal[i] = b8(nn.x * 0.5 + 0.5);
                normal[i + 1] = b8(nn.y * 0.5 + 0.5);
                normal[i + 2] = b8(nn.z * 0.5 + 0.5);
                normal[i + 3] = b8(rough / cov);
                glow[i] = b8(m.x * 0.5);
                glow[i + 1] = b8(m.y * 0.5);
                glow[i + 2] = b8(m.z * 0.5);
                glow[i + 3] = b8(env / cov);
            }
        }
    }
    let alpha: Vec<u8> = albedo.iter().skip(3).step_by(4).copied().collect();
    for t in [&mut albedo, &mut normal, &mut glow] {
        dilate(t, &mut mask.clone(), wu, hu, 6);
    }
    for (i, a) in alpha.iter().enumerate() {
        albedo[i * 4 + 3] = *a;
    }

    // geometry: a fine front and back skin with coarse slices between them,
    // which close the sides when a ship rolls
    let mut verts = vec![];
    let mut idx: Vec<u16> = vec![];
    let mut skin = |n: usize, frac: f32, side: f32| {
        let m = n + 1;
        let mut hs = vec![None; m * m];
        for j in 0..m {
            for i in 0..m {
                let p = vec2(-ex + 2.0 * ex * i as f32 / n as f32, -ey + 2.0 * ey * j as f32 / n as f32);
                hs[j * m + i] = f(p).map(|s| s.h);
            }
        }
        for _ in 0..3 {
            let was = hs.clone();
            for j in 0..m {
                for i in 0..m {
                    if was[j * m + i].is_some() {
                        continue;
                    }
                    let (mut a, mut c) = (0.0, 0.0);
                    for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (qi, qj) = (i as i32 + di, j as i32 + dj);
                        if qi < 0 || qj < 0 || qi >= m as i32 || qj >= m as i32 {
                            continue;
                        }
                        if let Some(v) = was[qj as usize * m + qi as usize] {
                            a += v;
                            c += 1.0;
                        }
                    }
                    if c > 0.0 {
                        hs[j * m + i] = Some(a / c);
                    }
                }
            }
        }
        let base = verts.len();
        for j in 0..m {
            for i in 0..m {
                let hh = hs[j * m + i].unwrap_or(0.0) * depth;
                verts.push(Vert {
                    pos: [-ex + 2.0 * ex * i as f32 / n as f32, -ey + 2.0 * ey * j as f32 / n as f32, hh * (-0.55 + 1.55 * frac)],
                    uv: [i as f32 / n as f32, j as f32 / n as f32],
                    side,
                });
            }
        }
        for j in 0..n {
            for i in 0..n {
                // skip cells with nothing in them
                let q = [j * m + i, j * m + i + 1, (j + 1) * m + i, (j + 1) * m + i + 1];
                if q.iter().all(|&k| hs[k].is_none()) {
                    continue;
                }
                let v = q.map(|k| (base + k) as u16);
                idx.extend_from_slice(&[v[0], v[1], v[2], v[2], v[1], v[3]]);
            }
        }
    };
    skin(n, 1.0, 1.0);
    skin(n, 0.0, -1.0);
    // side walls: trace the outline (marching squares) and join the two skins
    let c = (n as f32 * 1.7) as usize;
    let at = |i: usize, j: usize| vec2(-ex + 2.0 * ex * i as f32 / c as f32, -ey + 2.0 * ey * j as f32 / c as f32);
    let inside: Vec<bool> = (0..(c + 1) * (c + 1)).map(|k| f(at(k % (c + 1), k / (c + 1))).is_some()).collect();
    let cross = |a: Vec2, b: Vec2| {
        // a is inside, b outside
        let (mut lo, mut hi) = (a, b);
        for _ in 0..7 {
            let m = (lo + hi) * 0.5;
            if f(m).is_some() {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo
    };
    for j in 0..c {
        for i in 0..c {
            let cs = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let on = cs.map(|(x, y)| inside[y * (c + 1) + x]);
            let count = on.iter().filter(|&&b| b).count();
            if count == 0 || count == 4 {
                continue;
            }
            let mut pts = vec![];
            let mut mid = Vec2::ZERO;
            for k in 0..4 {
                let (a, b) = (at(cs[k].0, cs[k].1), at(cs[(k + 1) % 4].0, cs[(k + 1) % 4].1));
                match (on[k], on[(k + 1) % 4]) {
                    (true, false) => pts.push(cross(a, b)),
                    (false, true) => pts.push(cross(b, a)),
                    _ => {}
                }
                if on[k] {
                    mid += a / count as f32;
                }
            }
            for q in pts.chunks_exact(2) {
                let base = verts.len() as u16;
                for &p in q {
                    // look the material up just inside the edge so it passes the cut-out test
                    let t = p + (mid - p).normalize_or_zero() * kx * 2.2;
                    let hh = f(p).map(|s| s.h).unwrap_or(0.0) * depth;
                    let uv = [(t.x + ex) / (2.0 * ex), (t.y + ey) / (2.0 * ey)];
                    verts.push(Vert { pos: [p.x, p.y, hh], uv, side: 0.0 });
                    verts.push(Vert { pos: [p.x, p.y, hh * -0.55], uv, side: 0.0 });
                }
                idx.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
            }
        }
    }
    ModelData { verts, idx, w, h, albedo, normal, glow }
}

fn n3(p: Vec3, oct: i32, seed: i32) -> f32 {
    (fbm(vec2(p.x, p.y), oct, seed) + fbm(vec2(p.y + 7.3, p.z), oct, seed + 1) + fbm(vec2(p.z + 3.1, p.x - 5.7), oct, seed + 2)) / 3.0
}

/// A tumbling boulder: `ice` for comets, plain stone for drifting debris. Radius ~1.
pub fn rock(seed: i32, ice: bool) -> ModelData {
    let (w, h) = (256u32, 128u32);
    let dir = |u: f32, v: f32| {
        let (sp, cp) = (v * PI).sin_cos();
        let (st, ct) = (u * TAU).sin_cos();
        vec3(sp * ct, cp, sp * st)
    };
    let rad = |d: Vec3| {
        let big = n3(d * 1.3 + Vec3::splat(4.0), 3, seed);
        let pit = n3(d * 4.5 + Vec3::splat(9.0), 4, seed + 40);
        0.62 + big * 0.62 + (pit - 0.5) * 0.24
    };
    let pos = |u: f32, v: f32| {
        let d = dir(u, v);
        d * rad(d)
    };
    let (mut albedo, mut normal, mut glow) = (vec![], vec![], vec![]);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) / w as f32, ((y as f32 + 0.5) / h as f32).clamp(0.01, 0.99));
            let d = dir(u, v);
            let (e, f) = (0.004, 0.008);
            let tu = pos(u + e, v) - pos(u - e, v);
            let tv = pos(u, v + f) - pos(u, v - f);
            let mut n = tu.cross(tv).normalize_or_zero();
            if n.dot(d) < 0.0 {
                n = -n;
            }
            let g = n3(d * 9.0, 4, seed + 80);
            let crack = (1.0 - (n3(d * 3.4 + Vec3::splat(2.0), 4, seed + 120) - 0.5).abs() * 22.0).max(0.0);
            let (c, m, ro, en) = if ice {
                (mix3(vec3(0.30, 0.46, 0.62), vec3(0.85, 0.95, 1.0), g), vec3(0.15, 0.6, 1.1) * crack, 0.34, 0.6)
            } else {
                (mix3(vec3(0.13, 0.12, 0.14), vec3(0.42, 0.38, 0.36), g), Vec3::ZERO, 0.86, 0.04)
            };
            albedo.extend_from_slice(&[b8(c.x), b8(c.y), b8(c.z), 255]);
            normal.extend_from_slice(&[b8(n.x * 0.5 + 0.5), b8(n.y * 0.5 + 0.5), b8(n.z * 0.5 + 0.5), b8(ro)]);
            glow.extend_from_slice(&[b8(m.x * 0.5), b8(m.y * 0.5), b8(m.z * 0.5), b8(en)]);
        }
    }
    let (nu, nv) = (28usize, 18usize);
    let mut verts = vec![];
    let mut idx = vec![];
    for j in 0..=nv {
        for i in 0..=nu {
            let (u, v) = (i as f32 / nu as f32, j as f32 / nv as f32);
            let p = pos(if i == nu { 0.0 } else { u }, v);
            verts.push(Vert { pos: p.to_array(), uv: [u, v], side: 1.0 });
        }
    }
    let m = nu + 1;
    for j in 0..nv {
        for i in 0..nu {
            let a = (j * m + i) as u16;
            let (b, c, d) = (a + 1, a + m as u16, a + m as u16 + 1);
            idx.extend_from_slice(&[a, b, c, c, b, d]);
        }
    }
    ModelData { verts, idx, w, h, albedo, normal, glow }
}

// ───────────────────────── drawing ─────────────────────────

pub struct Model {
    bind: Bindings,
    count: i32,
}

/// One model placed in the scene.
#[derive(Clone, Copy)]
pub struct Inst<'a> {
    pub model: &'a Model,
    pub mat: Mat4,
    pub tint: Vec4,
    pub flash: Vec4, // colour + amount mixed over the lit surface
    pub flap: f32,   // wing bend, model units
    pub glow: f32,   // emission gain
}

/// Where a model sits: heading in the plane, nose pitch, roll about its own length.
pub fn place(pos: Vec2, z: f32, face: f32, pitch: f32, roll: f32, scale: f32) -> Mat4 {
    let q = Quat::from_rotation_z(face) * Quat::from_rotation_x(pitch) * Quat::from_rotation_y(roll);
    Mat4::from_scale_rotation_translation(Vec3::splat(scale), q, vec3(pos.x, pos.y, z))
}

pub fn inst(model: &Model, mat: Mat4) -> Inst<'_> {
    Inst { model, mat, tint: Vec4::ONE, flash: Vec4::ZERO, flap: 0.0, glow: 1.0 }
}

/// The light of a sector.
#[derive(Clone, Copy)]
pub struct Env {
    pub key: Vec3,
    pub sky: Vec3,
    pub ground: Vec3,
}

#[repr(C)]
struct Uniforms {
    mvp: Mat4,
    model: Mat4,
    tint: Vec4,
    flash: Vec4,
    par: Vec4,
    key: Vec4,
    sky: Vec4,
    ground: Vec4,
    eye: Vec4,
    lpos: [Vec4; LIGHTS],
    lcol: [Vec4; LIGHTS],
}

pub struct Renderer {
    pipe: Pipeline,
}

/// Perspective camera over `centre` whose z = 0 plane matches the 2D camera `m`.
pub fn camera(m: Mat4, centre: Vec2) -> Mat4 {
    let p = Mat4::from_cols(
        vec4(1.0, 0.0, 0.0, 0.0),
        vec4(0.0, 1.0, 0.0, 0.0),
        vec4(-centre.x / CAM_D, -centre.y / CAM_D, 0.0, -1.0 / CAM_D),
        vec4(0.0, 0.0, 0.0, 1.0),
    );
    let mut r = m * p;
    r.x_axis.z = 0.0;
    r.y_axis.z = 0.0;
    r.z_axis.z = -1.0 / 3000.0;
    r.w_axis.z = 0.0;
    r
}

/// Where a point at depth `z` lands on the game plane.
pub fn project(p: Vec2, z: f32, centre: Vec2) -> Vec2 {
    centre + (p - centre) * (CAM_D / (CAM_D - z))
}

impl Renderer {
    pub fn new() -> Renderer {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: VS, fragment: FS },
                ShaderMeta {
                    images: vec!["t_col".into(), "t_nor".into(), "t_glow".into()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            u("mvp", UniformType::Mat4),
                            u("model", UniformType::Mat4),
                            u("tint", UniformType::Float4),
                            u("flash", UniformType::Float4),
                            u("par", UniformType::Float4),
                            u("key", UniformType::Float4),
                            u("sky", UniformType::Float4),
                            u("ground", UniformType::Float4),
                            u("eye", UniformType::Float4),
                            u("lpos", UniformType::Float4).array(LIGHTS),
                            u("lcol", UniformType::Float4).array(LIGHTS),
                        ],
                    },
                },
            )
            .expect("model shader");
        let pipe = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("a_pos", VertexFormat::Float3),
                VertexAttribute::new("a_uv", VertexFormat::Float2),
                VertexAttribute::new("a_side", VertexFormat::Float1),
            ],
            shader,
            PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() },
        );
        Renderer { pipe }
    }

    pub fn upload(d: &ModelData) -> Model {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&d.verts));
        let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&d.idx));
        let images = [&d.albedo, &d.normal, &d.glow]
            .iter()
            .map(|px| {
                let t = ctx.new_texture_from_data_and_format(
                    px,
                    TextureParams {
                        width: d.w,
                        height: d.h,
                        format: TextureFormat::RGBA8,
                        allocate_mipmaps: true,
                        ..Default::default()
                    },
                );
                ctx.texture_generate_mipmaps(t);
                ctx.texture_set_min_filter(t, FilterMode::Linear, MipmapFilterMode::Linear);
                ctx.texture_set_mag_filter(t, FilterMode::Linear);
                t
            })
            .collect();
        Model { bind: Bindings { vertex_buffers: vec![vb], index_buffer: ib, images }, count: d.idx.len() as i32 }
    }

    /// Draw the models over whatever is already in `pass`. `cam` comes from [`camera`].
    pub fn draw(&self, pass: RenderPass, cam: Mat4, centre: Vec2, env: &Env, lights: &[(Vec3, Vec3, f32)], list: &[Inst]) {
        if list.is_empty() {
            return;
        }
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        let mut lpos = [Vec4::ZERO; LIGHTS];
        let mut lcol = [Vec4::ZERO; LIGHTS];
        for (i, (p, c, r)) in lights.iter().take(LIGHTS).enumerate() {
            lpos[i] = p.extend(1.0 / (r * r));
            lcol[i] = c.extend(0.0);
        }
        ctx.begin_pass(Some(pass), PassAction::Clear { color: None, depth: Some(1.0), stencil: None });
        ctx.apply_pipeline(&self.pipe);
        for i in list {
            ctx.apply_bindings(&i.model.bind);
            ctx.apply_uniforms(UniformsSource::table(&Uniforms {
                mvp: cam * i.mat,
                model: i.mat,
                tint: i.tint,
                flash: i.flash,
                par: vec4(i.flap, 0.0, 0.0, i.glow),
                key: env.key.extend(0.0),
                sky: env.sky.extend(0.0),
                ground: env.ground.extend(0.0),
                eye: vec4(centre.x, centre.y, CAM_D, 0.0),
                lpos,
                lcol,
            }));
            ctx.draw(0, i.model.count, 1);
        }
        ctx.end_render_pass();
    }
}

/// Longest axis scale of a placement (for effects that follow a model).
#[allow(dead_code)]
pub fn scale_of(m: &Mat4) -> f32 {
    Mat3::from_mat4(*m).x_axis.length()
}

const VS: &str = r#"#version 100
attribute vec3 a_pos;
attribute vec2 a_uv;
attribute float a_side;
varying highp vec3 v_pos;
varying mediump vec2 v_uv;
varying mediump float v_side;
uniform mat4 mvp;
uniform mat4 model;
uniform vec4 par;
void main() {
    vec3 p = a_pos;
    // wings beat as real geometry: the further out, the more they bend
    p.z += par.x * max(abs(p.x) - 6.0, 0.0);
    gl_Position = mvp * vec4(p, 1.0);
    v_pos = (model * vec4(p, 1.0)).xyz;
    v_uv = a_uv;
    v_side = a_side;
}
"#;

const FS: &str = r#"#version 100
precision highp float;
varying highp vec3 v_pos;
varying mediump vec2 v_uv;
varying mediump float v_side;
uniform sampler2D t_col;
uniform sampler2D t_nor;
uniform sampler2D t_glow;
uniform mat4 model;
uniform vec4 tint;
uniform vec4 flash;
uniform vec4 par;
uniform vec4 key;
uniform vec4 sky;
uniform vec4 ground;
uniform vec4 eye;
uniform vec4 lpos[8];
uniform vec4 lcol[8];

float ggx(float nh, float r) {
    float a = r * r;
    a *= a;
    float d = nh * nh * (a - 1.0) + 1.0;
    return a / (d * d + 0.0004);
}
// a dark studio with a broad soft light overhead, a strip either side and a warm floor
vec3 studio(vec3 r, float rough) {
    float up = -r.y;
    vec3 c = mix(ground.rgb * 0.5, sky.rgb, smoothstep(-0.7, 0.9, up));
    float w = 0.05 + rough * 0.45;
    c += key.rgb * 0.75 * smoothstep(0.62 - w, 0.62 + w, up) * smoothstep(-0.25 - w, 0.05 + w, r.z);
    c += sky.rgb * 0.9 * (1.0 - smoothstep(0.0, 0.10 + w, abs(r.x + 0.72))) * smoothstep(-0.6, 0.5, up);
    c += ground.rgb * 0.8 * (1.0 - smoothstep(0.0, 0.08 + w, abs(r.x - 0.80)));
    return c;
}
void main() {
    vec4 a = texture2D(t_col, v_uv);
    if (a.a < 0.5 && abs(v_side) > 0.5) discard;
    vec4 nt = texture2D(t_nor, v_uv);
    vec4 gt = texture2D(t_glow, v_uv);
    vec3 n = nt.xyz * 2.0 - 1.0;
    // slices between the skins face outward from the edge; the back skin faces away
    if (v_side < -0.5) n.z = -n.z;
    else if (v_side < 0.5) n.z *= 0.2;
    n = normalize((model * vec4(n, 0.0)).xyz);
    vec3 v = normalize(eye.xyz - v_pos);
    float rough = clamp(nt.a, 0.12, 1.0);
    float refl = gt.a;
    vec3 base = a.rgb * tint.rgb;
    base *= base * 0.35 + 0.75;
    float nv = max(dot(n, v), 0.0);
    vec3 f0 = mix(vec3(0.045), base * 0.8 + 0.2, refl);
    vec3 fr = f0 + (max(vec3(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0);

    // key light
    vec3 l = normalize(vec3(-0.42, -0.66, 0.62));
    float nl = max(dot(n, l), 0.0);
    float nh = max(dot(n, normalize(l + v)), 0.0);
    vec3 diff = key.rgb * nl * 0.95;
    vec3 spec = key.rgb * ggx(nh, rough) * nl * 0.22;
    // sky and ground fill
    diff += mix(ground.rgb, sky.rgb, 0.5 - 0.5 * n.y) * (0.30 + 0.25 * n.z);
    // moving lights: shots, engines, explosions
    for (int i = 0; i < 8; i++) {
        vec3 d = lpos[i].xyz - v_pos;
        float att = max(1.0 - dot(d, d) * lpos[i].w, 0.0);
        att *= att;
        d = normalize(d);
        float pl = max(dot(n, d) * 0.85 + 0.15, 0.0);
        diff += lcol[i].rgb * pl * att;
        spec += lcol[i].rgb * ggx(max(dot(n, normalize(d + v)), 0.0), rough) * pl * att * 0.18;
    }
    vec3 c = base * diff * (1.0 - refl * 0.45);
    c += min(spec * fr * 1.5, vec3(1.6));
    c += studio(reflect(-v, n), rough) * fr * (0.15 + refl * 0.62);
    // cool rim that lifts the outline off the dark
    c += sky.rgb * pow(1.0 - nv, 3.0) * 0.42;
    if (v_side < 0.5 && v_side > -0.5) c *= 0.7;
    c = c * 0.62 + gt.rgb * 1.5 * par.w;
    c = mix(c, flash.rgb, flash.a);
    // filmic shoulder: highlights roll off instead of clipping
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.25);
    gl_FragColor = vec4(c, 1.0) * tint.a;
}
"#;
