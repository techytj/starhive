//! Everything the player sees: sky, grid, 3D models, light, HUD, title and intro.
//!
//! The camera always shows the whole 600x800 play-field. Wider windows gain
//! side rails that carry the HUD; taller ones gain sky above and below.

use super::free::{turn, BEAM_WARN, BREACH_SECS, GEM_LIFE};
use super::*;
use crate::art::{Models, SECTORS};
use crate::r3d::{self, inst, place, Inst, Model};
use macroquad::miniquad;

/// What the current window can show, in play-field units.
pub struct View {
    pub pass: miniquad::RenderPass,
    pub cam: Mat4,
    pub rect: Rect,
    /// size of a rendered pixel in game units
    pub px: f32,
}

impl View {
    /// Width of one side rail.
    pub fn margin(&self) -> f32 {
        (self.rect.w - W) / 2.0
    }
    pub fn rails(&self) -> bool {
        self.margin() >= 170.0
    }
}

const MID: Vec2 = Vec2::new(W / 2.0, H / 2.0);
const DIM: Color = Color::new(0.62, 0.68, 0.84, 1.0);

/// A panel that is clear along `o`..`o + side` and reaches full shade most of
/// the way along `out`.
fn shade_from(o: Vec2, out: Vec2, side: Vec2, c: Color) {
    let mut vertices = vec![];
    let mut indices = vec![];
    for i in 0..=12u16 {
        let k = i as f32 / 12.0;
        let q = (k / 0.8).min(1.0);
        let col = with_a(c, c.a * q * q * (3.0 - 2.0 * q));
        for p in [o + out * k, o + out * k + side] {
            vertices.push(Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, col));
        }
        if i > 0 {
            let n = i * 2;
            indices.extend([n - 2, n - 1, n, n - 1, n + 1, n]);
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
}
fn fade(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) * 1.8).clamp(0.0, 1.0) * ((b - t) * 1.8).clamp(0.0, 1.0)
}

impl Game {
    pub(super) fn sector(&self) -> usize {
        if self.overdrive {
            return (self.over_t / 45.0) as usize % SECTORS.len();
        }
        ((self.stage.max(1) - 1) / 7) as usize % SECTORS.len()
    }

    pub fn draw(&self, v: &View) {
        self.draw_sky(v);
        match self.scene {
            Scene::Intro => self.draw_intro(v),
            Scene::Attract => self.draw_title(v),
            Scene::Operator => {
                draw_rectangle(v.rect.x, v.rect.y, v.rect.w, v.rect.h, Color::new(0.01, 0.01, 0.03, 0.82));
                self.draw_operator();
            }
            _ => {
                self.draw_world(v);
                self.draw_rails(v);
                self.draw_hud(v);
                self.draw_overlay();
            }
        }
        self.draw_hold();
    }

    /// Draw with light-adding blending.
    pub(super) fn additive(&self, f: impl FnOnce()) {
        gl_use_material(&self.art.additive);
        art::batch(f);
        gl_use_default_material();
    }

    fn planet(&self, k: usize, pos: Vec2, r: f32, turn: f32, bright: f32, alpha: f32) {
        let s = &SECTORS[k];
        let m = &self.art.planet_mat;
        gl_use_material(m);
        m.set_uniform("air", s.air.extend(s.ring));
        m.set_uniform("spin", vec4(turn, 1.25, -0.38, bright));
        spr(&self.art.planet[k], pos, r * 5.2, 0.0, Color::new(1.0, 1.0, 1.0, alpha));
        gl_use_default_material();
    }

    fn sky_tex(&self, k: usize, v: &View, bright: f32) {
        let r = v.rect;
        let h = r.w.max(r.h * 0.5) * 2.0;
        let tint = Color::new(bright, bright, bright, 1.0);
        let off = (self.scroll * 0.16) % h;
        for i in 0..2 {
            let y = r.y + off - h * i as f32;
            draw_texture_ex(&self.art.nebula[k], r.x, y, tint, DrawTextureParams { dest_size: Some(vec2(r.w, h)), ..Default::default() });
        }
    }

    fn draw_sky(&self, v: &View) {
        let a = &self.art;
        let k = self.sector();
        let r = v.rect;
        let play = !matches!(self.scene, Scene::Attract | Scene::Intro | Scene::Operator);
        let orbit = play && self.mode == Mode::Orbit;
        self.sky_tex(k, v, if play { 0.9 } else { 1.05 });
        if orbit {
            let air = SECTORS[k].air;
            self.additive(|| {
                for i in 0..10 {
                    let q = (self.t * 0.22 + i as f32 / 10.0).fract();
                    let s = 18.0 * (q * 3.6).exp();
                    spr(&a.ring, CEN, s * 2.0, 0.0, Color::new(air.x, air.y, air.z, q * (1.0 - q) * 0.45));
                }
                spr(&a.glow, CEN, 300.0, 0.0, Color::new(air.x, air.y, air.z, 0.3));
            });
        }
        self.additive(|| {
            for s in &self.stars {
                // the star field is seeded over the play-field; stretch it to the view
                let p = if orbit { s.p } else { vec2(r.x + s.p.x / W * r.w, r.y + s.p.y / H * r.h) };
                let tw = 0.7 + 0.3 * (self.t * 2.4 + s.tw).sin();
                let c = Color::new(0.75 + s.z * 0.25, 0.86, 1.0, (0.22 + s.z * 0.6) * tw);
                if orbit {
                    let q = (s.p.distance(CEN) / 400.0).min(1.5);
                    let dir = (s.p - CEN).normalize_or_zero();
                    spr_wh(&a.spark, p, vec2(1.6 + q * 2.4 * s.z, 4.0 + q * 22.0 * s.z), art::angle_up(dir), c);
                } else if self.warp_speed > 0.05 {
                    spr_wh(&a.spark, p, vec2(1.6 + s.z * 2.0, 4.0 + self.warp_speed * 110.0 * s.z), 0.0, c);
                } else {
                    spr(&a.glow, p, 1.6 + s.z * 3.6, 0.0, c);
                    if s.z > 0.95 {
                        spr(&a.flare, p, 16.0 * tw, 0.0, with_a(c, 0.35 * tw));
                    }
                }
            }
        });
        if !play {
            return;
        }
        let spin = self.t * SECTORS[k].spin;
        if orbit {
            self.planet(k, CEN, 52.0, spin * 3.0, 1.0, 1.0);
        } else if self.mode == Mode::Comet {
            // the colony world: scorched as it takes hits
            let dmg = (self.colony / 100.0).clamp(0.0, 1.0);
            self.planet(3, vec2(300.0, H + 640.0), 760.0, spin * 0.5, 0.8 - 0.35 * dmg, 1.0);
        } else {
            let wide = v.margin().max(0.0);
            let y = 210.0 + (self.stage_t * 1.6).min(140.0);
            self.planet(k, vec2(470.0 + wide * 0.45, y), 118.0 + wide * 0.16, spin, 0.62, 1.0);
        }
        // debris tumbling far below the play-field
        let mut list = vec![];
        for i in 0..11 {
            let f = i as f32;
            let z = -260.0 - (f * 97.0) % 520.0;
            let span = r.h * 1.8 + 300.0;
            let y = (f * 211.0 + self.scroll * (0.35 + 260.0 / -z * 0.3)) % span - span * 0.5 + MID.y;
            let x = MID.x + ((f * 0.618).fract() - 0.5) * r.w * 1.7;
            let q = Quat::from_euler(EulerRot::XYZ, self.t * 0.13 + f, self.t * 0.21 + f * 2.0, f);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(14.0 + (f * 13.0) % 34.0), q, vec3(x, y, z));
            let mut n = inst(&a.m.rock[i % a.m.rock.len()], m);
            n.tint = vec4(0.62, 0.62, 0.68, 1.0);
            list.push(n);
        }
        if !orbit {
            a.r3d.draw(v.pass, v.cam, MID, &SECTORS[k].env, &[], &list);
        }
    }

    /// Model, drawn width, half-extent and wing beat for an enemy.
    fn enemy_model(&self, e: &Enemy) -> (&Model, f32, f32, f32) {
        let m: &Models = &self.art.m;
        let beat = if e.st == St::Siege {
            if self.siege_step_i % 2 == 0 { 0.55 } else { -0.35 }
        } else {
            (e.anim * 13.0).sin() * 0.42
        };
        match e.kind {
            Kind::Drone if e.carrier => (&m.carrier, 58.0, 32.0, beat),
            Kind::Drone => (&m.drone, 58.0, 32.0, beat),
            Kind::Stinger => (&m.stinger, 58.0, 32.0, beat * 1.2),
            Kind::Warden if e.hp <= 1 => (&m.warden_dmg, 66.0, 32.0, beat * 0.5),
            Kind::Warden => (&m.warden, 66.0, 32.0, beat * 0.5),
            Kind::Saucer => (&m.saucer, 100.0, 48.0, 0.0),
            Kind::Comet => (&m.ice[e.slot % m.ice.len()], 40.0, 1.0, 0.0),
        }
    }

    fn enemy_inst(&self, e: &Enemy) -> Inst<'_> {
        let (m, size, ext, flap) = self.enemy_model(e);
        let s = size * e.scale / (2.0 * ext);
        let mut n = if e.kind == Kind::Comet {
            let q = Quat::from_euler(EulerRot::XYZ, e.anim * 0.9, e.face, e.anim * 0.6);
            inst(m, Mat4::from_scale_rotation_translation(Vec3::splat(40.0 * e.scale), q, e.pos.extend(0.0)))
        } else {
            let vel = (e.pos - e.prev) * 120.0;
            let side = vec2(e.face.cos(), e.face.sin());
            let mut roll = (vel.dot(side) / 260.0).clamp(-1.0, 1.0) * 0.8;
            if e.st == St::Dive && e.d < 240.0 {
                roll += TAU * ease(e.d / 240.0);
            }
            if e.captive || e.st == St::Beam {
                roll = 0.0;
            }
            let idle = (self.t * 1.3 + e.pos.x * 0.02).sin() * 0.10;
            let (pitch, roll) = if e.kind == Kind::Saucer { (0.55, (self.t * 2.0).sin() * 0.25) } else { (0.34 + idle, roll) };
            inst(m, place(e.pos, 0.0, e.face, pitch, roll, s))
        };
        n.flap = flap;
        if e.flash > 0.0 {
            n.flash = vec4(1.0, 1.0, 1.0, e.flash * if e.kind == Kind::Saucer { 0.35 } else { 0.9 });
        } else if self.freeze_t > 0.0 {
            n.flash = vec4(0.45, 0.80, 1.0, 0.45);
        } else if e.split {
            n.glow = 1.6 + (self.t * 8.0).sin() * 0.6;
        }
        n
    }

    pub(super) fn ship(&self, pos: Vec2, z: f32, face: f32, pitch: f32, roll: f32, size: f32) -> Inst<'_> {
        let mut n = inst(&self.art.m.player, place(pos, z, face, pitch, roll, size / 128.0));
        n.glow = 1.15 + 0.15 * (self.t * 40.0).sin();
        n
    }

    /// The detailed ship of the title and intro, with its exhaust.
    fn hero(&self, v: &View, env: &r3d::Env, mat: Mat4, glint: Vec3) {
        let burn = 1.0 + 0.07 * (self.t * 43.0).sin() + 0.05 * (self.t * 71.0).sin();
        let blink = (1.0 - (self.t * 0.8).fract() * 7.0).max(0.0);
        // the plume is behind the hull unless the engines point at the viewer
        let back = mat.transform_vector3(vec3(0.0, 1.0, 0.0));
        let front = back.z > 0.0;
        if !front {
            self.additive(|| self.plume(mat, burn));
        }
        self.art.m.hero.draw(v.pass, v.cam, MID, env, mat, glint, v.px, burn, blink);
        self.additive(|| {
            if front {
                self.plume(mat, burn);
            }
            // lights bleed a little into the lens
            let scale = back.length();
            for k in [-1.0, 1.0] {
                let p = mat.transform_point3(crate::hero::ENGINE * vec3(k, 1.0, 1.0));
                let q = r3d::project(p.truncate(), p.z, MID);
                spr(&self.art.glow, q, 34.0 * scale, 0.0, Color::new(0.20, 0.50, 1.0, 0.30 * burn));
            }
        });
    }

    fn plume(&self, mat: Mat4, burn: f32) {
        let a = &self.art;
        for k in [-1.0, 1.0] {
            let noz = crate::hero::ENGINE * vec3(k, 1.0, 1.0);
            let at = |d: f32| {
                let p = mat.transform_point3(noz + vec3(0.0, d, 0.0));
                (r3d::project(p.truncate(), p.z, MID), r3d::CAM_D / (r3d::CAM_D - p.z) * mat.x_axis.length())
            };
            // a soft sheath, a bright core, and shock diamonds inside it
            for i in 0..26 {
                let f = i as f32 / 25.0;
                let (p, s) = at(-1.0 + f * 46.0 * burn);
                let g = 1.0 - f;
                spr(&a.glow, p, (19.0 - 8.0 * f) * s, 0.0, Color::new(0.10, 0.34, 1.0, 0.24 * g * g));
                spr(&a.glow, p, (9.5 - 6.5 * f) * s, 0.0, Color::new(0.45, 0.78, 1.0, 0.42 * g * g));
            }
            for i in 0..5 {
                let f = i as f32;
                let (p, s) = at(3.0 + f * 5.6 * burn);
                spr(&a.glow, p, (6.4 - f * 0.9) * s, 0.0, Color::new(0.95, 0.97, 1.0, 0.75 - f * 0.13));
            }
        }
    }

    fn engine(&self, pos: Vec2, fwd: Vec2, s: f32) {
        let a = &self.art;
        let side = vec2(-fwd.y, fwd.x);
        let ang = art::angle_up(fwd);
        let fl = 0.85 + 0.15 * (self.t * 47.0).sin();
        for k in [-1.0, 1.0] {
            let noz = pos - fwd * 22.0 * s + side * k * 4.8 * s;
            spr(&a.glow, noz, 24.0 * fl * s, 0.0, Color::new(0.3, 0.75, 1.0, 0.9));
            spr_wh(&a.spark, noz - fwd * 15.0 * fl * s, vec2(7.0 * s, 36.0 * fl * s), ang, Color::new(0.35, 0.65, 1.0, 0.85));
            spr_wh(&a.spark, noz - fwd * 7.0 * s, vec2(3.6 * s, 15.0 * fl * s), ang, WHITE);
        }
    }

    fn lights(&self) -> Vec<(Vec3, Vec3, f32)> {
        let mut l: Vec<(Vec3, Vec3, f32)> = self
            .fx
            .lights
            .iter()
            .rev()
            .take(4)
            .map(|q| (q.pos.extend(60.0), vec3(q.color.r, q.color.g, q.color.b) * 3.2 * q.life / q.max, 210.0 * q.size.sqrt()))
            .collect();
        for s in self.shots.iter().rev().take(2) {
            l.push((s.pos.extend(34.0), vec3(0.3, 0.8, 1.3) * 1.5, 95.0));
        }
        for s in self.eshots.iter().rev().take(2) {
            l.push((s.pos.extend(34.0), vec3(1.4, 0.35, 0.6) * 1.3, 90.0));
        }
        l
    }

    fn forward(&self) -> Vec2 {
        if self.free {
            self.heading
        } else if self.mode == Mode::Orbit { (CEN - self.player.pos).normalize_or_zero() } else { vec2(0.0, -1.0) }
    }

    fn draw_world(&self, v: &View) {
        let a = &self.art;
        let k = self.sector();
        let air = SECTORS[k].air;
        if self.mode != Mode::Orbit {
            self.additive(|| self.grid.draw(&a.spark, air, if self.free { 1.0 } else { 0.55 }, self.arena, MID));
        }
        // bastions: stacked slices give the carved wall real thickness
        for b in &self.barriers {
            for s in 0..7 {
                let z = -30.0 + s as f32 * 5.0;
                let o = r3d::project(b.origin, z, MID);
                let q = r3d::project(b.origin + vec2(BW, BH), z, MID) - o;
                let c = if s == 6 { 1.0 } else { 0.22 + s as f32 * 0.05 };
                draw_texture_ex(&b.tex, o.x, o.y, Color::new(c, c, c, 1.0), DrawTextureParams { dest_size: Some(q), ..Default::default() });
            }
        }
        self.fx.draw_smoke(a);
        self.fx.draw_shards();

        // ── solid models ──
        let mut list: Vec<Inst> = vec![];
        if let Some(b) = &self.boss {
            let shake = if b.dying > 0.0 { vec2(gen_range(-3.0, 3.0), gen_range(-3.0, 3.0)) } else { Vec2::ZERO };
            let hit = vec4(1.0, 0.75, 0.6, b.flash * 0.35);
            let sway = (b.t * 0.45).cos() * 0.28;
            match b.kind {
                BossKind::Queen => {
                    for i in 0..2 {
                        if b.pods[i] > 0 {
                            list.push(inst(&a.m.pod, place(b.pod_pos(i) + shake, 6.0, 0.0, 0.3, sway, 56.0 / 48.0)));
                        }
                    }
                    let mut q = inst(&a.m.queen, place(b.pos + shake, 0.0, b.face, 0.26 + (b.t * 0.9).sin() * 0.06, sway, 200.0 / 192.0));
                    q.flash = hit;
                    q.flap = if b.rift { (self.t * 9.0).sin() * 0.16 } else { 0.0 };
                    list.push(q);
                    for i in 0..b.plates.len() {
                        if b.plates[i] > 0 {
                            let mut p = inst(&a.m.plate, place(b.plate_pos(i) + shake, 26.0, b.plate_ang(i), 0.0, 0.35, 1.0));
                            let d = 1.0 - 0.16 * (3 - b.plates[i].min(3)) as f32;
                            p.tint = vec4(d, d, d, 1.0);
                            list.push(p);
                        }
                    }
                }
                BossKind::Leviathan => {
                    let n = b.segs.len();
                    let mut prev = b.pos;
                    for (i, &s) in b.segs.iter().enumerate() {
                        let k = 1.12 - 0.5 * i as f32 / 12.0;
                        let wave = (b.t * 4.0 - i as f32 * 0.7).sin();
                        let mut q = inst(&a.m.levi_seg, place(s + shake, wave * 9.0 - 6.0, art::angle_down((prev - s).normalize_or_zero()), 0.15, wave * 0.35, k));
                        q.flash = vec4(0.6, 1.0, 0.85, b.flash * 0.10);
                        q.glow = 0.8 + 0.8 * (self.t * 6.0 - i as f32 * 0.9).sin().max(0.0);
                        let d = 0.62 + 0.38 * (b.plates[i.min(n - 1)] as f32 / 5.0).min(1.0);
                        q.tint = vec4(d, d, d, 1.0);
                        list.push(q);
                        prev = s;
                    }
                    let rear = if b.lunge > 0.0 && b.lunge < 0.85 { -0.5 } else { 0.22 };
                    let mut q = inst(&a.m.levi_head, place(b.pos + shake, 16.0, b.face, rear, (b.t * 2.0).sin() * 0.14, 0.98));
                    q.flash = vec4(0.7, 1.0, 0.9, b.flash * 0.30);
                    q.glow = if b.lunge > 0.0 { 2.0 } else { 1.1 };
                    list.push(q);
                }
                BossKind::Citadel => {
                    let bob = (b.t * 0.7).sin() * 0.04;
                    let mut q = inst(&a.m.citadel, place(b.pos + shake, -8.0, b.face, 0.10 + bob, bob * 0.6, 1.0));
                    q.flash = vec4(1.0, 0.75, 0.6, b.flash * 0.07);
                    list.push(q);
                    for i in 0..b.pods.len() {
                        let p = b.pod_pos(i);
                        if b.pods[i] > 0 {
                            list.push(inst(&a.m.turret, place(p + shake, 24.0, art::angle_down((self.player.pos - p).normalize_or_zero()), 0.0, 0.0, 1.0)));
                        }
                    }
                    let c = b.core();
                    let slide = b.open * 21.0;
                    if b.open < 0.97 {
                        for (s, r) in [(1.0, 0.0), (-1.0, PI)] {
                            list.push(inst(&a.m.shutter, place(c + turn(vec2(s * slide, 0.0), b.face) + shake, 34.0 - b.open * 10.0, b.face + r, 0.0, s * 0.12 * b.open, 0.9 - b.open * 0.12)));
                        }
                    }
                }
            }
        }
        for e in self.enemies.iter().filter(|e| e.st != St::Wait) {
            list.push(self.enemy_inst(e));
            if e.captive {
                let mut c = self.ship(e.pos - turn(vec2(0.0, 40.0), e.face), 0.0, e.face, 0.3, 0.0, 52.0);
                c.tint = vec4(1.2, 0.35, 0.4, 1.0);
                list.push(c);
            }
        }
        let p = &self.player;
        let show = p.alive && !(p.invuln > 0.0 && (self.t * 20.0).sin() < 0.0) && self.scene != Scene::GameOver;
        let fwd = self.forward();
        let pang = art::angle_up(fwd);
        if show {
            let two: &[f32] = if p.dual && !self.free { &[-16.0, 16.0] } else { &[0.0] };
            for &o in two {
                list.push(self.ship(p.pos + vec2(-fwd.y, fwd.x) * o, 0.0, pang, -0.30, p.bank * 3.4, 66.0));
            }
            for (i, &kind) in self.wings.iter().enumerate() {
                let wp = wing_pos(self.mode, p.pos, p.ang, i);
                let f = if self.mode == Mode::Orbit { (CEN - wp).normalize_or_zero() } else { fwd };
                let m = match kind {
                    Kind::Warden => &a.m.warden,
                    Kind::Stinger => &a.m.stinger,
                    _ => &a.m.drone,
                };
                let mut n = inst(m, place(wp, 0.0, art::angle_down(f), 0.3, p.bank * 2.0, 46.0 / 64.0));
                n.flap = (self.t * 13.0 + i as f32).sin() * 0.4;
                n.tint = vec4(0.7, 1.0, 1.1, 1.0);
                list.push(n);
            }
        }
        for c in &self.caps {
            if c.kind == Pow::Rescue {
                list.push(self.ship(c.pos, 0.0, c.t * 2.0, -0.3, 0.0, 60.0));
                continue;
            }
            let q = c.kind.color();
            let mut n = inst(&a.m.orb, place(c.pos, 0.0, 0.0, (c.t * 2.0).sin() * 0.4, (c.t * 1.6).cos() * 0.5, 0.68));
            n.tint = vec4(q.r, q.g, q.b, 1.0);
            list.push(n);
        }
        a.r3d.draw(v.pass, v.cam, MID, &SECTORS[k].env, &self.lights(), &list);

        self.additive(|| self.draw_light(show, fwd, pang));
        for c in &self.caps {
            font::center(c.kind.letter(), c.pos.x, c.pos.y - 7.0, 2.0, Color::new(0.03, 0.03, 0.08, 0.95));
        }
        self.fx.draw_text();
        if self.fx.flash > 0.0 {
            draw_rectangle(v.rect.x, v.rect.y, v.rect.w, v.rect.h, Color::new(1.0, 0.95, 0.9, self.fx.flash * 0.4));
        }
    }

    /// Everything that glows, over the models.
    fn draw_light(&self, show: bool, fwd: Vec2, pang: f32) {
        let a = &self.art;
        let p = &self.player;
        for b in &self.barriers {
            let sweep = ((self.t * 0.35 + b.origin.x * 0.003).fract() * 1.6 - 0.3) * BW;
            spr_wh(&a.glow, b.origin + vec2(sweep, BH * 0.3), vec2(26.0, 40.0), 0.3, Color::new(0.3, 0.8, 1.0, 0.12));
        }
        for e in self.enemies.iter().filter(|e| e.st != St::Wait) {
            if e.kind == Kind::Comet {
                let back = -e.vel.normalize_or_zero();
                for k in 0..9 {
                    let f = k as f32 / 9.0;
                    let wob = vec2((self.t * 9.0 + k as f32).sin(), 0.0) * 5.0 * f;
                    spr(&a.glow, e.pos + (back * (10.0 + 24.0 * k as f32) + wob) * e.scale, (94.0 - 52.0 * f) * e.scale, 0.0, Color::new(0.30, 0.65, 1.0, 0.30 * (1.0 - f)));
                }
            }
            if e.st == St::Pulled {
                spr(&a.glow, e.pos, 60.0, 0.0, Color::new(1.0, 0.6, 0.2, 0.5));
            }
            if e.carrier {
                spr(&a.glow, e.pos, 74.0 * e.scale, 0.0, Color::new(1.0, 0.7, 0.2, 0.22 + 0.2 * (self.t * 6.0).sin()));
            }
            if e.split {
                spr(&a.glow, e.pos, 56.0 * e.scale, 0.0, Color::new(1.0, 0.2, 0.9, 0.25));
            }
            if e.diving() {
                let back = (e.prev - e.pos).normalize_or_zero();
                spr(&a.glow, e.pos + back * 12.0, 36.0 * e.scale, 0.0, Color::new(1.0, 0.35, 0.7, 0.35));
                spr_wh(&a.spark, e.pos + back * 34.0, vec2(9.0, 52.0), art::angle_up(back), Color::new(1.0, 0.4, 0.8, 0.35));
            }
        }
        // arrivals: a tightening ring shows where, before anything can hurt you
        for e in self.enemies.iter().filter(|e| e.st == St::Rift) {
            let k = (e.timer / e.delay.max(0.01)).clamp(0.0, 1.0);
            let c = match e.kind {
                Kind::Drone if e.carrier => YELLOW,
                Kind::Drone => MAGENTA,
                Kind::Stinger => GREEN,
                Kind::Warden => VIOLET,
                _ => RED,
            };
            spr(&a.ring, e.pos, 34.0 + 70.0 * k, 0.0, with_a(c, 0.9 - 0.6 * k));
            spr(&a.glow, e.pos, 60.0, 0.0, with_a(c, 0.4 * (1.0 - k)));
        }
        for e in self.enemies.iter().filter(|e| e.st == St::Hunt) {
            if e.kind == Kind::Saucer {
                for i in 0..3 {
                    let q = 1.0 - (self.t * 0.8 + i as f32 / 3.0).fract();
                    spr(&a.ring, e.pos, 60.0 + 190.0 * q, 0.0, Color::new(1.0, 0.35, 0.3, 0.35 * (1.0 - q)));
                }
                spr(&a.glow, e.pos, 150.0 + 60.0 * (e.timer / 11.0), 0.0, Color::new(1.0, 0.25, 0.2, 0.25 + 0.3 * (e.timer / 11.0)));
            } else if e.carrier {
                let d = e.vel.normalize_or_zero();
                spr_wh(&a.spark, e.pos - d * 34.0, vec2(12.0, 80.0), art::angle_up(d), Color::new(1.0, 0.75, 0.2, 0.55));
            }
        }
        // shards: bright, then blinking as they run out
        for g in &self.gems {
            let left = GEM_LIFE - g.t;
            if left < 1.0 && (self.t * 22.0).sin() < 0.0 {
                continue;
            }
            let s = 1.0 + (self.t * 7.0 + g.pos.x).sin() * 0.12;
            spr(&a.glow, g.pos, 26.0 * s, 0.0, Color::new(0.2, 1.0, 0.6, 0.5));
            for r in [0.0, PI / 2.0] {
                spr_wh(&a.spark, g.pos, vec2(8.0, 17.0) * s, g.t * 2.4 + r, Color::new(0.65, 1.0, 0.82, 1.0));
            }
        }
        // the capture beam
        for e in self.enemies.iter().filter(|e| e.st == St::Beam && e.timer > 1.2) {
            let k = ((e.timer - 1.2) * 3.0).min(1.0) * ((4.3 - e.timer) * 4.0).clamp(0.0, 1.0);
            for i in 0..12 {
                let q = (i as f32 / 12.0 + self.t * 0.9).fract();
                let y = 30.0 + q * 330.0;
                let c = Color::new(0.45 + 0.4 * q, 0.35, 1.0, 0.75 * k * (1.0 - q * 0.6));
                spr_wh(&a.ring, e.pos + vec2(0.0, y), vec2(2.0 * (14.0 + y * 0.19), 26.0), 0.0, c);
            }
            spr_wh(&a.glow, e.pos + vec2(0.0, 190.0), vec2(170.0, 400.0), 0.0, Color::new(0.5, 0.3, 1.0, 0.30 * k));
        }
        if let Some(b) = &self.boss {
            if b.kind == BossKind::Citadel && b.beam > 0.0 && b.dying <= 0.0 {
                let f = turn(vec2(0.0, 1.0), b.face);
                let ang = art::angle_up(f);
                for o in b.ports() {
                    let m = o + f * 480.0;
                    if b.beaming() {
                        let w = 1.0 + 0.12 * (self.t * 60.0).sin();
                        let len = vec2(1.0, 960.0);
                        // a solid shaft: the glow's middle row stretched from the port outward
                        let shaft = |width: f32, c: Color| {
                            let size = vec2(width * w, len.y);
                            draw_texture_ex(&a.glow, m.x - size.x / 2.0, m.y - size.y / 2.0, c, DrawTextureParams { dest_size: Some(size), rotation: ang, source: Some(Rect::new(0.0, 62.0, 128.0, 4.0)), ..Default::default() });
                        };
                        shaft(130.0, Color::new(1.0, 0.35, 0.10, 0.5));
                        shaft(54.0, Color::new(1.0, 0.60, 0.25, 0.9));
                        shaft(24.0, WHITE);
                        spr(&a.flare, o, 150.0 * w, self.t * 3.0, Color::new(1.0, 0.8, 0.5, 1.0));
                    } else {
                        let k = b.beam / BEAM_WARN;
                        spr_wh(&a.spark, m, vec2(3.0 + 5.0 * k, 960.0), ang, Color::new(1.0, 0.4, 0.2, 0.35 + 0.5 * k * (self.t * 30.0).sin().abs()));
                        spr(&a.ring, o, 90.0 * (1.0 - k) + 14.0, 0.0, Color::new(1.0, 0.6, 0.3, k));
                    }
                }
            }
            if b.kind == BossKind::Leviathan && b.lunge > 0.0 && b.lunge < 0.9 {
                spr_wh(&a.glow, vec2(b.aim.x, 460.0), vec2(120.0, 900.0), 0.0, Color::new(0.2, 1.0, 0.7, 0.22 * (self.t * 24.0).sin().abs()));
            }
            if b.hint > 0.0 && b.dying <= 0.0 && !b.rift {
                let k = (b.hint * 2.0).min(1.0);
                let r = 70.0 + (self.t * 6.0).sin().abs() * 18.0;
                spr(&a.ring, b.core(), r, 0.0, Color::new(1.0, 0.9, 0.3, 0.9 * k));
                spr(&a.ring, b.core(), r * 0.62, 0.0, Color::new(1.0, 0.4, 0.2, 0.7 * k));
            }
            let pulse = 0.6 + 0.4 * (self.t * 5.0).sin();
            spr(&a.glow, b.core(), 110.0, 0.0, if b.kind == BossKind::Leviathan { Color::new(0.1, 1.0, 0.7, 0.25 * pulse + b.flash * 0.4) } else { Color::new(1.0, 0.25, 0.15, (0.25 * pulse + b.flash * 0.4) * if b.kind == BossKind::Citadel { b.open } else { 1.0 }) });
        }
        if p.alive && self.tractor_t > 0.0 {
            let k = self.tractor_t.min(0.4) / 0.4;
            let flick = 0.85 + 0.15 * (self.t * 31.0).sin();
            spr_wh(&a.glow, p.pos + fwd * 170.0, vec2(90.0, 360.0), pang, Color::new(1.0, 0.55, 0.15, 0.35 * k * flick));
            spr_wh(&a.glow, p.pos + fwd * 170.0, vec2(30.0, 340.0), pang, Color::new(1.0, 0.85, 0.5, 0.35 * k));
            for j in 0..5 {
                let f = (self.t * 1.6 + j as f32 / 5.0).fract();
                let dd = 320.0 * (1.0 - f);
                spr(&a.ring, p.pos + fwd * dd, 18.0 + dd * 0.22, 0.0, Color::new(1.0, 0.6, 0.2, 0.6 * k * f));
            }
        }
        if show {
            for i in 0..self.wings.len() {
                spr(&a.glow, wing_pos(self.mode, p.pos, p.ang, i), 40.0, 0.0, Color::new(0.3, 0.9, 1.0, 0.25));
            }
            if p.dual && !self.free {
                for o in [-16.0, 16.0] {
                    self.engine(p.pos + vec2(o, 0.0), fwd, 1.0);
                }
            } else {
                self.engine(p.pos, fwd, 1.0);
            }
            if p.shield {
                let pulse = 0.75 + 0.25 * (self.t * 4.0).sin();
                spr(&a.glow, p.pos, 110.0, 0.0, Color::new(0.2, 0.5, 1.0, 0.16));
                spr(&a.shield, p.pos, 84.0, self.t * 0.4, Color::new(0.35, 0.75, 1.0, 0.75 * pulse));
                spr(&a.shield, p.pos, 80.0, -self.t * 0.25 + 1.0, Color::new(0.6, 0.4, 1.0, 0.35));
            }
        }
        for s in &self.shots {
            let k = if s.orbit { (s.pos.distance(CEN) / ORBIT_R).clamp(0.35, 1.0) } else { 1.0 };
            let dir = s.vel.normalize_or_zero();
            let ang = art::angle_up(dir);
            spr(&a.glow, s.pos, 32.0 * k, 0.0, Color::new(0.2, 0.55, 1.0, 0.4));
            spr_wh(&a.spark, s.pos - dir * 16.0 * k, vec2(8.0 * k, 56.0 * k), ang, Color::new(0.2, 0.5, 1.0, 0.55));
            spr_wh(&a.bolt, s.pos, vec2(10.0 * k, 36.0 * k), ang, Color::new(0.8, 0.97, 1.0, 1.0));
        }
        for s in &self.eshots {
            let k = if s.orbit { (s.pos.distance(CEN) / ORBIT_R).clamp(0.4, 1.2) } else { 1.0 };
            let (c, sz) = if s.big { (Color::new(1.0, 0.35, 0.40, 1.0), 20.0) } else { (Color::new(1.0, 0.45, 0.85, 1.0), 15.0) };
            let dir = s.vel.normalize_or_zero();
            spr_wh(&a.spark, s.pos - dir * 9.0 * k, vec2(sz * 0.8 * k, sz * 2.4 * k), art::angle_up(dir), with_a(c, 0.45));
            spr(&a.glow, s.pos, sz * 2.3 * k, 0.0, with_a(c, 0.5));
            spr(&a.plasma, s.pos, sz * k, self.t * 8.0, c);
            spr(&a.glow, s.pos, sz * 0.55 * k, 0.0, WHITE);
        }
        for c in &self.caps {
            spr(&a.glow, c.pos, 74.0, 0.0, with_a(c.kind.color(), 0.4));
        }
        if let Some((c, r)) = self.nova_wave {
            let k = (1.0 - r / 1100.0).max(0.0);
            spr(&a.ring, c, r * 2.0, 0.0, Color::new(1.0, 0.9, 0.5, k));
            spr(&a.ring, c, r * 1.9, 0.0, Color::new(1.0, 0.4, 0.9, k * 0.7));
        }
        self.fx.draw_glow(a);
    }

    // ───────────────────────── HUD ─────────────────────────

    /// Glass panels either side of the play-field, with a lit edge.
    fn draw_rails(&self, v: &View) {
        let r = v.rect;
        let air = SECTORS[self.sector()].air;
        let (l, rr) = (300.0 - self.arena, 300.0 + self.arena);
        let shade = Color::new(0.012, 0.014, 0.035, 0.52);
        if l > r.x {
            // eased in from the wall, so a planet behind it isn't cut in two
            shade_from(vec2(l, r.y), vec2(r.x - l, 0.0), vec2(0.0, r.h), shade);
            shade_from(vec2(rr, r.y), vec2(r.x + r.w - rr, 0.0), vec2(0.0, r.h), shade);
            self.additive(|| {
                let c = |a: f32| Color::new(air.x, air.y, air.z, a);
                for x in [l, rr] {
                    spr_wh(&self.art.spark, vec2(x, MID.y), vec2(3.0, r.h * 1.25), 0.0, c(0.9));
                    spr_wh(&self.art.glow, vec2(x, MID.y), vec2(46.0, r.h * 1.3), 0.0, c(0.14));
                }
            });
        }
        if r.y < 0.0 {
            // tall window: quiet bands above and below
            shade_from(vec2(r.x, 0.0), vec2(0.0, r.y), vec2(r.w, 0.0), shade);
            shade_from(vec2(r.x, H), vec2(0.0, r.y + r.h - H), vec2(r.w, 0.0), shade);
        }
    }

    fn meter(&self, x: f32, y: f32, w: f32, h: f32, k: f32, a: Color, b: Color) {
        draw_rectangle(x - 2.0, y - 2.0, w + 4.0, h + 4.0, Color::new(0.03, 0.04, 0.09, 0.85));
        draw_rectangle_lines(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 1.0, Color::new(0.5, 0.6, 0.85, 0.35));
        let n = 24;
        for i in 0..n {
            let f0 = i as f32 / n as f32;
            if f0 >= k {
                break;
            }
            let f1 = ((i + 1) as f32 / n as f32).min(k);
            let c = Color::new(a.r + (b.r - a.r) * f0, a.g + (b.g - a.g) * f0, a.b + (b.b - a.b) * f0, 1.0);
            draw_rectangle(x + f0 * w, y, (f1 - f0) * w + 0.3, h, c);
        }
        draw_rectangle(x, y, w * k, h * 0.35, Color::new(1.0, 1.0, 1.0, 0.28));
    }

    fn tags(&self) -> Vec<(String, Color, Option<f32>)> {
        let mut t = vec![];
        let k = (self.player.weapon_t / 18.0).clamp(0.0, 1.0);
        match self.player.weapon {
            Weapon::Single => {}
            Weapon::Twin if self.player.dual => t.push(("DUAL SHIP".to_string(), CYAN, None)),
            Weapon::Twin => t.push(("TWIN SHOT".to_string(), CYAN, Some(k))),
            Weapon::Spread => t.push(("WIDE SHOT".to_string(), GREEN, Some(k))),
        }
        if self.player.shield {
            t.push(("SHIELD".into(), Color::new(0.5, 0.7, 1.0, 1.0), None));
        }
        if !self.wings.is_empty() {
            t.push((format!("WINGMEN {}", self.wings.len()), ORANGE, None));
        }
        if self.freeze_t > 0.0 {
            t.push(("TIME FREEZE".into(), Color::new(0.75, 0.95, 1.0, 1.0), Some(self.freeze_t / 4.0)));
        }
        if self.warp_pending {
            t.push(("HYPERWARP".into(), MAGENTA, None));
        }
        t
    }

    fn life_icons(&self, x: f32, y: f32, step: f32, n: i32) {
        let env = &SECTORS[0].env;
        let _ = env;
        for i in 0..n {
            let c = vec2(x + i as f32 * step, y);
            // a small ship: hull, wings and engine
            let col = Color::new(0.75, 0.88, 1.0, 1.0);
            draw_triangle(c + vec2(0.0, -9.0), c + vec2(-3.4, 6.0), c + vec2(3.4, 6.0), col);
            draw_triangle(c + vec2(0.0, -1.0), c + vec2(-9.0, 7.0), c + vec2(9.0, 7.0), Color::new(0.35, 0.6, 0.95, 1.0));
            draw_rectangle(c.x - 1.4, c.y + 6.0, 2.8, 3.0, Color::new(0.4, 0.95, 1.0, 1.0));
        }
    }

    fn draw_hud(&self, v: &View) {
        let best = self.scores.best(self.overdrive).max(self.score);
        let nova_ready = self.nova >= 1.0;
        let nova_c = if nova_ready && (self.t * 5.0).sin() > 0.0 { YELLOW } else { MAGENTA };
        let lives = self.lives.clamp(0, 7);
        if v.rails() {
            // wide window: the HUD lives in the rails, the play-field stays clear
            let l = v.rect.x + 26.0;
            let r = v.rect.x + v.rect.w - 26.0;
            font::text("SCORE", l, 44.0, 1.7, DIM);
            font::text(&format!("{}", self.score), l, 66.0, 3.1, WHITE);
            font::text("HIGH SCORE", l, 122.0, 1.7, DIM);
            font::text(&format!("{best}"), l, 142.0, 2.3, YELLOW);
            let m = self.multiplier();
            if m > 1 {
                font::text("MULTIPLIER", l, 200.0, 1.7, DIM);
                font::text(&format!("X{m}"), l, 222.0, 4.6, YELLOW);
            }
            for (i, (t, c, k)) in self.tags().iter().enumerate() {
                let y = 560.0 + i as f32 * 40.0;
                font::text(t, l, y, 1.8, *c);
                if let Some(k) = k {
                    self.meter(l + 2.0, y + 19.0, 118.0, 3.0, *k, *c, *c);
                }
            }
            font::right("STAGE", r, 44.0, 1.7, DIM);
            font::right(&if self.overdrive { "OD".into() } else { format!("{:02}", self.stage) }, r, 66.0, 4.4, WHITE);
            let air = SECTORS[self.sector()].air;
            font::right(SECTORS[self.sector()].name, r, 118.0, 1.5, Color::new(air.x, air.y, air.z, 1.0));
            font::right("SHIPS", r, 610.0, 1.7, DIM);
            self.life_icons(r - 10.0 - (lives - 1).max(0) as f32 * 22.0, 642.0, 22.0, lives);
            font::right(if nova_ready { "NOVA READY" } else { "NOVA" }, r, 690.0, 1.7, if nova_ready { nova_c } else { DIM });
            self.meter(r - 130.0, 712.0, 128.0, 8.0, self.nova, MAGENTA, CYAN);
            if self.settings.coin_mode {
                font::right(&format!("CREDIT {}", self.credits), r, 750.0, 1.6, DIM);
            }
        } else {
            font::text("SCORE", 20.0, 12.0, 1.6, DIM);
            font::text(&format!("{}", self.score), 20.0, 31.0, 2.8, WHITE);
            font::center("HIGH SCORE", 300.0, 12.0, 1.6, DIM);
            font::center(&format!("{best}"), 300.0, 31.0, 2.4, YELLOW);
            font::right("STAGE", W - 20.0, 12.0, 1.6, DIM);
            font::right(&if self.overdrive { "OD".into() } else { format!("{:02}", self.stage) }, W - 20.0, 31.0, 2.8, WHITE);
            self.life_icons(28.0, H - 20.0, 21.0, lives);
            let mut x = 28.0 + lives as f32 * 21.0 + 6.0;
            for (t, c, _) in self.tags().iter().take(2) {
                font::text(t, x, H - 25.0, 1.5, *c);
                x += font::width(t, 1.5) + 12.0;
            }
            self.meter(W - 170.0, H - 19.0, 150.0, 7.0, self.nova, MAGENTA, CYAN);
            font::right(if nova_ready { "NOVA READY" } else { "NOVA" }, W - 20.0, H - 38.0, 1.5, if nova_ready { nova_c } else { DIM });
            let m = self.multiplier();
            if m > 1 {
                font::right(&format!("X{m}"), W - 20.0, 66.0, 3.4, YELLOW);
            }
        }

        if let Some(b) = &self.boss {
            if !b.entering || b.pos.y > 0.0 {
                let y = if v.rails() { 30.0 } else { 78.0 };
                let k = (b.hp.max(0) as f32 / b.max_hp as f32).clamp(0.0, 1.0);
                font::center(b.name(), 300.0, y, 1.8, Color::new(1.0, 0.75, 0.7, 1.0));
                draw_rectangle(110.0, y + 20.0, 380.0 * (b.shown / b.max_hp as f32).clamp(0.0, 1.0), 9.0, Color::new(1.0, 0.95, 0.9, 0.8));
                self.meter(110.0, y + 20.0, 380.0, 9.0, k, RED, if k < 0.5 { ORANGE } else { MAGENTA });
            }
            if b.hint > 0.0 && b.dying <= 0.0 {
                let k = (b.hint * 2.0).min(1.0);
                let (h1, h2) = b.hint_text();
                font::center(h1, 300.0, 396.0, 3.0, Color::new(1.0, 0.9, 0.3, k));
                font::center(h2, 300.0, 430.0, 1.6, Color::new(1.0, 0.75, 0.5, k));
            }
        }
        if self.mode == Mode::Breach && self.torn && self.phase == Phase::Active {
            let y = if v.rails() { 26.0 } else { 78.0 };
            if self.overdrive {
                font::center(&format!("{}:{:02}", self.over_t as u32 / 60, self.over_t as u32 % 60), 300.0, y, 3.0, WHITE);
            } else {
                font::center("SEAL THE BREACH", 300.0, y, 1.6, DIM);
                self.meter(150.0, y + 20.0, 300.0, 8.0, (self.breach_t / BREACH_SECS).clamp(0.0, 1.0), CYAN, WHITE);
            }
        }
        if self.free {
            let y = if v.rails() { 252.0 } else { 104.0 };
            if v.rails() {
                font::text(&format!("{} SHARDS", self.shards), v.rect.x + 26.0, y + 16.0, 1.6, GREEN);
            } else {
                font::right(&format!("{} SHARDS", self.shards), W - 20.0, y, 1.5, GREEN);
            }
        }
        if self.mode == Mode::Comet && self.scene == Scene::Play {
            let y = if v.rails() { 30.0 } else { 78.0 };
            let hp = 1.0 - (self.colony / 100.0).clamp(0.0, 1.0);
            let c = if hp > 0.6 { GREEN } else if hp > 0.3 { YELLOW } else { RED };
            font::center(&format!("COLONY SHIELD   {} COMETS LEFT", self.comets_left), 300.0, y, 1.6, DIM);
            self.meter(110.0, y + 20.0, 380.0, 9.0, hp, c, c);
        }
    }

    // ───────────────────────── title ─────────────────────────

    /// The metal logo. `t` is seconds since the letters started arriving.
    fn logo(&self, c: Vec2, width: f32, t: f32) -> Vec<Inst<'_>> {
        let adv: Vec<f32> = art::TITLE.chars().map(|c| if c == 'I' { 30.0 } else { 55.0 }).collect();
        let total: f32 = adv.iter().sum();
        let s = width / total;
        let mut x = -total / 2.0;
        let mut out = vec![];
        for (i, a) in adv.iter().enumerate() {
            let k = ease((t - i as f32 * 0.09) / 0.7);
            let home = c + vec2(x + a / 2.0, 0.0) * s;
            x += a;
            if t < i as f32 * 0.09 {
                continue;
            }
            let sway = (self.t * 0.7 + i as f32 * 0.35).sin();
            let m = place(home, (1.0 - k) * 760.0, (1.0 - k) * 1.2, 0.20 + (self.t * 0.9 + i as f32 * 0.3).cos() * 0.07 + (1.0 - k) * 2.0, sway * 0.22 + (1.0 - k) * 3.0, s);
            let mut n = inst(&self.art.m.logo[i], m);
            n.tint = vec4(0.40, 0.44, 0.54, 1.0);
            n.glow = 0.9 + 0.35 * (self.t * 2.0 - i as f32 * 0.5).sin().max(0.0);
            n.flash = vec4(1.0, 1.0, 1.0, (1.0 - (t - i as f32 * 0.09 - 0.55).abs() * 5.0).clamp(0.0, 0.8));
            out.push(n);
        }
        out
    }

    fn draw_title(&self, v: &View) {
        let a = &self.art;
        let r = v.rect;
        let wide = r.w > 900.0;
        let t = self.scene_t;
        let env = &SECTORS[self.sector()].env;
        let k = self.sector();
        // a world filling the lower corner, the hive streaming past it
        let (pp, pr) = if wide { (vec2(r.x + r.w * 0.13, r.y + r.h * 0.98), r.h * 0.44) } else { (vec2(MID.x, r.y + r.h * 0.93 + r.w * 0.95), r.w * 0.95) };
        self.planet(k, pp, pr, self.t * SECTORS[k].spin, if wide { 0.95 } else { 0.45 }, 1.0);
        let mut far = vec![];
        for i in 0..22 {
            let f = i as f32;
            let q = (self.t * 0.028 + f / 22.0).fract();
            // a column receding toward a point behind the hero ship, clear of the menu
            let bend = (q * 5.0 + 0.6).sin();
            let (from, to) = if wide { (vec2(1.12, 0.98), vec2(0.70, 0.46)) } else { (vec2(1.25, 0.52), vec2(0.12, 0.33)) };
            let k = vec2(from.x + (to.x - from.x) * q, from.y + (to.y - from.y) * q);
            let p = vec2(r.x + r.w * k.x, r.y + r.h * k.y) + vec2(bend * 26.0, ((f * 7.0) % 5.0 - 2.0) * 17.0) * (1.2 - q);
            let z = -120.0 - q * 1500.0;
            let p = MID + (p - MID) * ((r3d::CAM_D - z) / r3d::CAM_D);
            let m = [&a.m.drone, &a.m.stinger, &a.m.drone, &a.m.warden][i % 4];
            let mut n = inst(m, place(p, z, PI / 2.0 + 0.2 * bend, 0.7, (self.t + f).sin() * 0.4, 0.95));
            n.flap = (self.t * 12.0 + f).sin() * 0.4;
            n.tint = vec4(0.8, 0.8, 0.86, 1.0);
            far.push(n);
        }
        a.r3d.draw(v.pass, v.cam, MID, env, &[], &far);

        let ly = if wide { r.y + r.h * 0.23 } else { r.y + r.h * 0.18 };
        let lw = if wide { (r.w * 0.74).min(1060.0) } else { r.w * 0.90 };
        let air = SECTORS[k].air;
        self.additive(|| {
            spr_wh(&a.glow, vec2(MID.x, ly), vec2(lw * 1.4, lw * 0.42), 0.0, Color::new(air.x * 0.6, air.y * 0.5, air.z, 0.30));
        });
        // the hero ship banks slowly beside the menu
        // (menu bars are 330 wide: it gets the room to the right of them)
        let room = r.w * 0.5 - 165.0;
        let hero = if wide { vec2(r.x + r.w - room * 0.53, r.y + r.h * 0.655) } else { vec2(MID.x, r.y + r.h * 0.42) };
        let hs = if wide { (room * 0.80).min(430.0) } else { 215.0 };
        let bob = vec2(0.0, (self.t * 1.1).sin() * 9.0);
        let glint = vec3(MID.x + (self.t * 0.8).sin() * lw * 0.7, ly - 40.0, 190.0);
        let lights = [(glint, vec3(1.2, 1.4, 1.8) * 1.1, 300.0), (hero.extend(120.0) + vec3(-120.0, 60.0, 0.0), vec3(1.2, 0.4, 0.9) * 1.4, 320.0)];
        let list = self.logo(vec2(MID.x, ly), lw, t);
        if self.title_page == 0 {
            // slow, unhurried banking that shows off the top and both flanks
            let pitch = -0.70 + (self.t * 0.43).sin() * 0.17;
            let roll = (self.t * 0.5).sin() * 0.62 - 0.04;
            let face = 0.55 + (self.t * 0.31).sin() * 0.10;
            self.hero(v, env, place(hero + bob, 60.0, face, pitch, roll, hs / 128.0), glint);
        }
        a.r3d.draw(v.pass, v.cam, MID, env, &lights, &list);

        let up = ease((t - 0.9) / 0.6);
        let ty = ly + lw * 0.115 + 24.0;
        font::center("DEFEND THE GRID. BREAK THE HIVE.", MID.x, ty, if wide { 2.3 } else { 1.9 }, Color::new(0.80, 0.90, 1.0, up));
        let top = ty + if wide { 78.0 } else { r.h * 0.275 };
        match self.title_page {
            0 => self.draw_menu(v, if wide { r.x + r.w * 0.5 } else { MID.x }, top, up),
            1 => self.draw_scores(top - if wide { 20.0 } else { 190.0 }, up),
            _ => self.draw_howto(top - if wide { 20.0 } else { 190.0 }, up),
        }
        let foot = r.y + r.h - 34.0;
        let note = if self.settings.coin_mode { format!("CREDIT {}", self.credits) } else { "FREE PLAY".into() };
        font::text(&note, r.x + 28.0, foot, 1.6, DIM);
        font::right(&format!("V{}", crate::update::CURRENT), r.x + r.w - 28.0, foot, 1.6, DIM);
        if self.pad_name.is_some() {
            font::center("CONTROLLER READY", MID.x, foot, 1.6, GREEN);
        }
    }

    /// One line of a menu, with the lit bar behind the chosen one.
    pub(super) fn menu_item(&self, name: &str, x: f32, yy: f32, on: bool, up: f32) {
        let w = 330.0;
        if on {
            let p = 0.75 + 0.25 * (self.t * 4.0).sin();
            draw_rectangle(x - w / 2.0, yy - 11.0, w, 40.0, Color::new(0.10, 0.22, 0.42, 0.60 * up));
            self.additive(|| {
                let c = Color::new(0.35, 0.80, 1.0, p * up);
                spr_wh(&self.art.spark, vec2(x, yy - 11.0), vec2(2.4, w * 1.05), PI / 2.0, c);
                spr_wh(&self.art.spark, vec2(x, yy + 29.0), vec2(2.4, w * 1.05), PI / 2.0, c);
                spr_wh(&self.art.glow, vec2(x, yy + 9.0), vec2(w * 1.2, 74.0), 0.0, with_a(c, 0.22 * up));
            });
        }
        let c = if on { Color::new(1.0, 1.0, 1.0, up) } else { Color::new(0.66, 0.74, 0.90, 0.85 * up) };
        font::center(name, x, yy, if on { 2.8 } else { 2.5 }, c);
    }

    fn draw_menu(&self, v: &View, x: f32, y: f32, up: f32) {
        let wide = v.rect.w > 900.0;
        let step = if wide { 50.0 } else { 58.0 };
        for (i, name) in super::MENU.iter().take(super::MENU_LEN).enumerate() {
            self.menu_item(name, x, y + i as f32 * step + (1.0 - up) * 40.0, i == self.title_sel, up);
        }
        let hint = if self.settings.coin_mode && self.credits == 0 { "INSERT COIN" } else { super::MENU_HINT[self.title_sel] };
        font::center(hint, x, y + super::MENU_LEN as f32 * step + 14.0, 1.6, with_a(DIM, up));
    }

    fn draw_scores(&self, y: f32, up: f32) {
        for (c, (name, table)) in [("CLASSIC", &self.scores.table), ("OVERDRIVE", &self.scores.over)].iter().enumerate() {
            let x = if c == 0 { 24.0 } else { 324.0 };
            draw_rectangle(x, y, 252.0, 340.0, Color::new(0.02, 0.03, 0.08, 0.72 * up));
            font::text(name, x + 18.0, y + 20.0, 2.4, with_a(if c == 0 { CYAN } else { MAGENTA }, up));
            for (i, (n, s)) in table.iter().take(5).enumerate() {
                let yy = y + 76.0 + i as f32 * 50.0;
                font::text(&format!("{}", i + 1), x + 18.0, yy, 2.0, with_a(DIM, up));
                font::text(n, x + 46.0, yy, 2.4, with_a(WHITE, up));
                font::right(&format!("{s}"), x + 236.0, yy, 2.2, with_a(YELLOW, up));
            }
        }
    }

    fn draw_howto(&self, y: f32, up: f32) {
        draw_rectangle(4.0, y, 592.0, 372.0, Color::new(0.02, 0.03, 0.08, 0.76 * up));
        font::text("KEYBOARD", 178.0, y + 18.0, 1.6, with_a(DIM, up));
        font::text("CONTROLLER", 396.0, y + 18.0, 1.6, with_a(DIM, up));
        let lines = [
            ("MOVE", "WASD / ARROWS", "LEFT STICK"),
            ("FIRE", "SPACE", "A / RB"),
            ("AIM (BREACH)", "ARROWS / MOUSE", "RIGHT STICK"),
            ("NOVA", "X / SHIFT", "B / RT"),
            ("PAUSE", "P / ENTER", "START"),
        ];
        for (i, (k, kb, pad)) in lines.iter().enumerate() {
            let yy = y + 48.0 + i as f32 * 32.0;
            font::text(k, 22.0, yy, 1.8, with_a(CYAN, up));
            font::text(kb, 178.0, yy, 1.8, with_a(WHITE, up));
            font::text(pad, 396.0, yy, 1.8, with_a(YELLOW, up));
        }
        let tips = [
            "CLASSIC STAGES: TWO SHOTS AT A TIME. MAKE THEM COUNT.",
            "A WARDEN'S BEAM STEALS YOUR SHIP. SHOOT IT TO WIN IT BACK.",
            "BREACH: FLY ANYWHERE, AIM ANYWHERE, GRAB SHARDS FAST.",
            "MORE SHARDS, BIGGER MULTIPLIER. DYING RESETS IT.",
        ];
        for (i, s) in tips.iter().enumerate() {
            font::text(s, 22.0, y + 234.0 + i as f32 * 30.0, 1.45, with_a(Color::new(0.85, 0.90, 1.0, 1.0), up));
        }
    }

    // ───────────────────────── intro ─────────────────────────

    fn draw_intro(&self, v: &View) {
        let a = &self.art;
        let t = self.scene_t;
        let r = v.rect;
        let env = &SECTORS[0].env;
        // the colony world falls away as the camera pulls back
        let k = ease(t / 9.0);
        self.planet(3, vec2(MID.x + r.w * 0.16, MID.y + r.h * (0.62 - 0.22 * k)), r.h * (0.62 - 0.34 * k), t * 0.012, 0.95, 1.0);
        let (mut list, mut near) = (vec![], vec![]);
        // act three's ship: where it is by now
        let q = (t - 6.3) / 2.9;
        let ship_z = 640.0 - ease(q) * 700.0 - (q - 0.6).max(0.0).powi(2) * 5200.0;
        // act two: the swarm pours over the camera
        if t > 3.0 {
            for i in 0..46 {
                let f = i as f32;
                let q = (t - 3.0 - f * 0.055) / 3.4;
                if !(0.0..1.0).contains(&q) {
                    continue;
                }
                let z = 820.0 - q * q * 2300.0;
                let ang = f * 2.4;
                let p = MID + vec2(ang.cos() * (60.0 + (f * 31.0) % 210.0), -40.0 + ang.sin() * 150.0 - q * 120.0);
                let m = [&a.m.drone, &a.m.stinger, &a.m.warden][i % 3];
                let mut n = inst(m, place(p, z, PI + (f * 0.7).sin() * 0.3, 0.9, (t * 2.0 + f).sin() * 0.5, 0.95));
                n.flap = (t * 13.0 + f).sin() * 0.45;
                if t > 6.3 && z > ship_z { &mut near } else { &mut list }.push(n);
            }
        }
        let lights = [(vec3(MID.x, MID.y + 120.0, 420.0), vec3(1.2, 0.5, 1.0) * 2.0, 520.0)];
        a.r3d.draw(v.pass, v.cam, MID, env, &lights, &list);
        // act three: one ship goes after them
        if t > 6.3 && ship_z > -2600.0 {
            let p = vec2(MID.x + (1.0 - ease(q)) * 150.0, MID.y + 190.0 - q * 170.0);
            self.hero(v, env, place(p, ship_z, 0.0, 0.95, (1.0 - ease(q)) * 5.0, 120.0 / 128.0), vec3(MID.x, MID.y - 200.0, 300.0));
            a.r3d.draw(v.pass, v.cam, MID, env, &lights, &near);
        }
        // cinema bars, captions, fades
        let bar = r.h * 0.10;
        draw_rectangle(r.x, r.y, r.w, bar, BLACK);
        draw_rectangle(r.x, r.y + r.h - bar, r.w, bar, BLACK);
        let y = r.y + r.h - bar - 62.0;
        let s = if r.w > 900.0 { 2.6 } else { 1.75 };
        for (from, to, line) in [
            (0.5, 3.1, "ONE BY ONE, THE OUTER COLONIES WENT DARK."),
            (3.5, 6.2, "SOMETHING HAD BUILT A HIVE BETWEEN THE STARS."),
            (6.7, 9.0, "ONE SHIP STILL ANSWERS THE CALL."),
        ] {
            font::center(line, MID.x, y, s, Color::new(0.90, 0.95, 1.0, fade(t, from, to)));
        }
        font::right("PRESS FIRE TO SKIP", r.x + r.w - 26.0, r.y + r.h - bar * 0.5 - 6.0, 1.5, with_a(DIM, (t - 1.0).clamp(0.0, 0.7)));
        let black = (1.0 - t / 0.9).max(0.0);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.0, 0.0, 0.0, black));
        let white = ((t - super::INTRO_T + 0.35) / 0.35).clamp(0.0, 1.0);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, white * white));
    }
}
