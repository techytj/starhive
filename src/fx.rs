//! Particle effects: layered fireballs, smoke, sparks, shockwaves and score pop-ups.

use crate::art::{spr, spr_wh, Art};
use crate::font;
use macroquad::prelude::*;
use macroquad::rand::gen_range;

#[derive(Clone, Copy, PartialEq)]
pub enum PKind {
    Spark,
    Fire,
    Smoke,
    Ring,
    Flare,
    Dot,
    Shard,
}

pub struct Particle {
    kind: PKind,
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max: f32,
    size: f32,
    grow: f32,
    rot: f32,
    spin: f32,
    color: Color,
    drag: f32,
}

/// A brief light thrown by an explosion onto the 3D models.
pub struct Light {
    pub pos: Vec2,
    pub color: Color,
    pub size: f32,
    pub life: f32,
    pub max: f32,
}

pub struct Popup {
    pos: Vec2,
    text: String,
    life: f32,
    color: Color,
}

#[derive(Default)]
pub struct Fx {
    parts: Vec<Particle>,
    pops: Vec<Popup>,
    pub lights: Vec<Light>,
    /// blasts for the grid: where and how hard
    pub punches: Vec<(Vec2, f32)>,
    pub shake: f32,
    pub flash: f32,
}

fn rand_dir() -> Vec2 {
    let a = gen_range(0.0, std::f32::consts::TAU);
    vec2(a.cos(), a.sin())
}

impl Fx {
    pub fn clear(&mut self) {
        self.parts.clear();
        self.pops.clear();
        self.lights.clear();
        self.punches.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, kind: PKind, pos: Vec2, vel: Vec2, life: f32, size: f32, grow: f32, color: Color, drag: f32) {
        self.parts.push(Particle {
            kind,
            pos,
            vel,
            life,
            max: life,
            size,
            grow,
            rot: gen_range(0.0, 6.28),
            spin: gen_range(-2.0, 2.0),
            color,
            drag,
        });
    }

    pub fn sparks(&mut self, pos: Vec2, n: usize, speed: f32, c: Color) {
        for _ in 0..n {
            let v = rand_dir() * gen_range(speed * 0.3, speed);
            self.add(PKind::Spark, pos, v, gen_range(0.25, 0.6), gen_range(3.0, 6.0), 0.0, c, 3.0);
        }
    }

    pub fn hit(&mut self, pos: Vec2, c: Color) {
        self.sparks(pos, 6, 260.0, c);
        self.add(PKind::Flare, pos, Vec2::ZERO, 0.12, 30.0, 60.0, c, 0.0);
    }

    pub fn explode(&mut self, pos: Vec2, tint: Color, scale: f32) {
        let s = scale;
        self.lights.push(Light { pos, color: Color::new(tint.r * 0.4 + 0.6, tint.g * 0.4 + 0.4, tint.b * 0.4 + 0.25, 1.0), size: s, life: 0.5, max: 0.5 });
        self.punches.push((pos, s));
        self.add(PKind::Flare, pos, Vec2::ZERO, 0.22, 70.0 * s, 160.0 * s, WHITE, 0.0);
        self.add(PKind::Ring, pos, Vec2::ZERO, 0.45, 20.0 * s, 260.0 * s, tint, 0.0);
        for _ in 0..(10.0 * s) as usize + 4 {
            let v = rand_dir() * gen_range(20.0, 120.0) * s;
            let c = Color::new(1.0, gen_range(0.5, 0.85), gen_range(0.2, 0.4), 1.0);
            self.add(PKind::Fire, pos + rand_dir() * gen_range(0.0, 8.0) * s, v, gen_range(0.35, 0.7), gen_range(16.0, 30.0) * s, 30.0 * s, c, 2.5);
        }
        for _ in 0..(6.0 * s) as usize + 2 {
            let v = rand_dir() * gen_range(10.0, 60.0) * s;
            let c = Color::new(0.22, 0.16, 0.28, 0.75);
            self.add(PKind::Smoke, pos, v, gen_range(0.8, 1.5), gen_range(18.0, 30.0) * s, 34.0 * s, c, 1.5);
        }
        self.sparks(pos, (18.0 * s) as usize, 420.0 * s.sqrt(), tint);
        for _ in 0..(8.0 * s) as usize {
            let v = rand_dir() * gen_range(80.0, 260.0) * s.sqrt();
            self.add(PKind::Dot, pos, v, gen_range(0.4, 0.9), gen_range(3.0, 5.0), 0.0, tint, 1.2);
        }
        self.shake = self.shake.max(3.0 * s);
    }

    /// Chunks of armour and crystal knocked off a bastion; `dir` is the rough blast direction.
    pub fn shards(&mut self, pos: Vec2, dir: Vec2, n: usize) {
        for i in 0..n {
            let v = (dir * gen_range(60.0, 200.0) + rand_dir() * gen_range(30.0, 150.0)).clamp_length_max(320.0);
            let c = if i % 3 == 0 {
                Color::new(0.3, 0.85, 1.0, 1.0)
            } else {
                Color::new(0.45, 0.5, 0.62, 1.0)
            };
            self.add(PKind::Shard, pos, v, gen_range(0.5, 1.1), gen_range(1.4, 3.2), 0.0, c, 1.0);
        }
    }

    pub fn ring(&mut self, pos: Vec2, c: Color, size: f32, life: f32) {
        self.add(PKind::Ring, pos, Vec2::ZERO, life, 10.0, size / life, c, 0.0);
    }

    pub fn trail(&mut self, pos: Vec2, vel: Vec2, c: Color, size: f32) {
        self.add(PKind::Fire, pos, vel, 0.18, size, -size * 3.0, c, 4.0);
    }

    pub fn popup(&mut self, pos: Vec2, text: String, c: Color) {
        self.pops.push(Popup { pos, text, life: 1.1, color: c });
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.parts {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.vel *= (-p.drag * dt).exp();
            if p.kind == PKind::Shard {
                p.vel.y += 420.0 * dt;
                p.spin *= 1.0;
                p.rot += p.spin * dt * 4.0;
            }
            p.size = (p.size + p.grow * dt).max(0.0);
            p.rot += p.spin * dt;
        }
        self.parts.retain(|p| p.life > 0.0);
        for l in &mut self.lights {
            l.life -= dt;
        }
        self.lights.retain(|l| l.life > 0.0);
        for p in &mut self.pops {
            p.life -= dt;
            p.pos.y -= 30.0 * dt;
        }
        self.pops.retain(|p| p.life > 0.0);
        self.shake *= (-dt * 9.0).exp();
        self.flash = (self.flash - dt * 2.5).max(0.0);
    }

    pub fn count(&self) -> usize {
        self.parts.len()
    }

    /// Smoke goes under everything bright, drawn with normal alpha blending.
    pub fn draw_shards(&self) {
        for p in self.parts.iter().filter(|p| p.kind == PKind::Shard) {
            let t = (p.life / p.max).min(1.0);
            let mut c = p.color;
            c.a = (t * 2.0).min(1.0);
            draw_rectangle_ex(p.pos.x, p.pos.y, p.size * 1.6, p.size, DrawRectangleParams { offset: vec2(0.5, 0.5), rotation: p.rot, color: c });
            let hl = Color::new(1.0, 1.0, 1.0, c.a * 0.5);
            draw_rectangle_ex(p.pos.x, p.pos.y, p.size * 1.6, p.size * 0.35, DrawRectangleParams { offset: vec2(0.5, 1.2), rotation: p.rot, color: hl });
        }
    }

    pub fn draw_smoke(&self, art: &Art) {
        for p in self.parts.iter().filter(|p| p.kind == PKind::Smoke) {
            let t = p.life / p.max;
            let mut c = p.color;
            c.a *= t * t;
            spr(&art.smoke, p.pos, p.size, p.rot, c);
        }
    }

    /// Everything that emits light, drawn additively.
    pub fn draw_glow(&self, art: &Art) {
        for p in &self.parts {
            let t = p.life / p.max;
            match p.kind {
                PKind::Smoke | PKind::Shard => {}
                PKind::Spark => {
                    let mut c = p.color;
                    c.a = t;
                    let ang = crate::art::angle_up(p.vel.normalize_or_zero());
                    let len = (p.vel.length() * 0.05).clamp(4.0, 22.0);
                    spr_wh(&art.spark, p.pos, vec2(p.size, len), ang, c);
                }
                PKind::Fire => {
                    // white-hot → amber → deep red
                    let c = if t > 0.6 {
                        Color::new(1.0, 0.95, 0.8, 1.0)
                    } else {
                        Color::new(p.color.r, p.color.g * (0.4 + t), p.color.b * t, t * 1.5)
                    };
                    spr(&art.smoke, p.pos, p.size, p.rot, c);
                    spr(&art.glow, p.pos, p.size * 1.4, 0.0, Color::new(c.r, c.g * 0.6, c.b * 0.3, c.a * 0.35));
                }
                PKind::Ring => {
                    let mut c = p.color;
                    c.a = t * 0.9;
                    spr(&art.ring, p.pos, p.size, 0.0, c);
                }
                PKind::Flare => {
                    let mut c = p.color;
                    c.a = t;
                    spr(&art.flare, p.pos, p.size, 0.0, c);
                }
                PKind::Dot => {
                    let mut c = p.color;
                    c.a = t;
                    spr(&art.glow, p.pos, p.size * 3.0, 0.0, c);
                }
            }
        }
    }

    pub fn draw_text(&self) {
        for p in &self.pops {
            let mut c = p.color;
            c.a = (p.life * 2.0).min(1.0);
            font::center(&p.text, p.pos.x, p.pos.y, 2.0, c);
        }
    }
}
