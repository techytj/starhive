//! STARHIVE game rules: five rotating stage types that blend classic
//! shoot-'em-up ideas into one run.
//!
//! * SWARM    – waves fly in on curved paths, lock into a breathing formation,
//!   then peel off in dives (wardens bring stinger escorts).
//! * SIEGE    – a marching block that speeds up as it thins, crystal barriers,
//!   a raiding saucer, and kamikaze divers in later cycles.
//! * ORBIT    – you circle a ring around a planet core; aliens spiral out of
//!   the centre into rotating rings and lunge outward at you.
//! * GAUNTLET – a no-fire bonus run: shoot as many fly-throughs as you can.
//! * HIVE QUEEN – boss with rotating armour plates, turret pods and bullet patterns.
//!
//! Plus: power-up capsules, a kill-chain multiplier, the NOVA smart bomb,
//! and HYPERWARP capsules that skip you ahead for a big bonus.

use crate::art::{self, spr, spr_wh, Art};
use crate::font;
use crate::fx::Fx;
use crate::input::Input;
use crate::path::{mirror, Path};
use crate::scores::Scores;
use crate::settings::{self, Settings};
use crate::sfx::{Sfx, Track};
use macroquad::prelude::*;
use macroquad::rand::gen_range;
use std::f32::consts::{PI, TAU};

pub const W: f32 = 600.0;
pub const H: f32 = 800.0;
const CEN: Vec2 = Vec2::new(300.0, 425.0);
const ORBIT_R: f32 = 300.0;
const PY: f32 = 725.0;

const CYAN: Color = Color::new(0.25, 0.9, 1.0, 1.0);
const MAGENTA: Color = Color::new(1.0, 0.25, 0.75, 1.0);
const YELLOW: Color = Color::new(1.0, 0.88, 0.3, 1.0);
const GREEN: Color = Color::new(0.4, 1.0, 0.45, 1.0);
const RED: Color = Color::new(1.0, 0.28, 0.3, 1.0);
const ORANGE: Color = Color::new(1.0, 0.6, 0.2, 1.0);
const VIOLET: Color = Color::new(0.65, 0.45, 1.0, 1.0);
const STEEL: Color = Color::new(0.78, 0.84, 0.95, 1.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Swarm,
    Siege,
    Orbit,
    Comet,
    Gauntlet,
    Boss,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drone,
    Stinger,
    Warden,
    Saucer,
    Comet,
}

#[derive(Clone, Copy, PartialEq)]
enum St {
    Wait,
    Enter,
    Home,
    Form,
    Dive,
    Siege,
    Spiral,
    Ring,
    Lunge,
    Fly,
    Cross,
    /// free-flying: comets, splitter fragments, released captives
    Drift,
    /// caught in the tractor beam
    Pulled,
}

struct Enemy {
    kind: Kind,
    pos: Vec2,
    prev: Vec2,
    hp: i32,
    carrier: bool,
    st: St,
    path: Option<Path>,
    d: f32,
    speed: f32,
    delay: f32,
    slot: usize,
    flash: f32,
    anim: f32,
    face: f32,
    fire_cd: f32,
    shots: i32,
    r: f32,
    th: f32,
    timer: f32,
    vel: Vec2,
    scale: f32,
    dead: bool,
    escort: bool,
    nova_hit: bool,
    split: bool,
    mini: bool,
}

impl Enemy {
    fn new(kind: Kind, slot: usize) -> Enemy {
        Enemy {
            kind,
            pos: vec2(-100.0, -100.0),
            prev: vec2(-100.0, -100.0),
            hp: if kind == Kind::Warden { 2 } else { 1 },
            carrier: false,
            st: St::Wait,
            path: None,
            d: 0.0,
            speed: 360.0,
            delay: 0.0,
            slot,
            flash: 0.0,
            anim: gen_range(0.0, 1.0),
            face: 0.0,
            fire_cd: 0.0,
            shots: 0,
            r: 0.0,
            th: 0.0,
            timer: 0.0,
            vel: Vec2::ZERO,
            scale: 1.0,
            dead: false,
            escort: false,
            nova_hit: false,
            split: false,
            mini: false,
        }
    }
    fn radius(&self) -> f32 {
        let r = match self.kind {
            Kind::Drone => 15.0,
            Kind::Stinger => 14.0,
            Kind::Warden => 20.0,
            Kind::Saucer => 26.0,
            Kind::Comet => 34.0,
        };
        r * self.scale
    }
    fn diving(&self) -> bool {
        matches!(self.st, St::Dive | St::Lunge)
    }
    fn points(&self) -> u32 {
        let (a, b) = match self.kind {
            Kind::Drone => (100, 200),
            Kind::Stinger => (160, 320),
            Kind::Warden => (400, 800),
            Kind::Saucer => (0, 0),
            Kind::Comet => match self.r as i32 {
                3 => (250, 250),
                2 => (150, 150),
                _ => (100, 100),
            },
        };
        if self.diving() { b } else { a }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Weapon {
    Single,
    Twin,
    Spread,
}

struct Player {
    pos: Vec2,
    x: f32,
    vx: f32,
    ang: f32,
    va: f32,
    alive: bool,
    respawn: f32,
    invuln: f32,
    cd: f32,
    weapon: Weapon,
    shield: bool,
    weapon_t: f32,
    bank: f32,
    y: f32,
    vy: f32,
}

struct Shot {
    pos: Vec2,
    vel: Vec2,
    orbit: bool,
}

struct EShot {
    pos: Vec2,
    vel: Vec2,
    orbit: bool,
    big: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Pow {
    Twin,
    Spread,
    Shield,
    Nova,
    Warp,
    Tractor,
    Freeze,
}

impl Pow {
    fn color(self) -> Color {
        match self {
            Pow::Twin => CYAN,
            Pow::Spread => GREEN,
            Pow::Shield => Color::new(0.4, 0.6, 1.0, 1.0),
            Pow::Nova => YELLOW,
            Pow::Warp => MAGENTA,
            Pow::Tractor => ORANGE,
            Pow::Freeze => Color::new(0.75, 0.95, 1.0, 1.0),
        }
    }
    fn letter(self) -> &'static str {
        match self {
            Pow::Twin => "T",
            Pow::Spread => "W",
            Pow::Shield => "S",
            Pow::Nova => "N",
            Pow::Warp => "H",
            Pow::Tractor => "C",
            Pow::Freeze => "F",
        }
    }
}

struct Cap {
    pos: Vec2,
    vel: Vec2,
    kind: Pow,
    t: f32,
}

/// A siege bastion: its own high-resolution image that gets carved pixel by
/// pixel, with molten rims that cool to scorch marks.
struct Barrier {
    origin: Vec2,
    img: Image,
    base: Vec<u8>,
    tex: Texture2D,
    hot: Vec<(usize, f32)>,
    dirty: bool,
    seed: u32,
}
const BW: f32 = 80.0;
const BH: f32 = 50.0;

impl Barrier {
    fn new(cx: f32, y: f32, art: &Image, seed: u32) -> Barrier {
        let img = art.clone();
        let tex = Texture2D::from_image(&img);
        tex.set_filter(FilterMode::Linear);
        Barrier { origin: vec2(cx - BW / 2.0, y), base: img.bytes.clone(), img, tex, hot: vec![], dirty: false, seed }
    }
    fn k(&self) -> f32 {
        self.img.width as f32 / BW
    }
    fn alpha_at(&self, p: Vec2) -> u8 {
        let k = self.k();
        let q = (p - self.origin) * k;
        if q.x < 0.0 || q.y < 0.0 || q.x >= self.img.width as f32 || q.y >= self.img.height as f32 {
            return 0;
        }
        let i = (q.y as usize * self.img.width as usize + q.x as usize) * 4;
        self.img.bytes[i + 3]
    }
    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed & 0xFFFF) as f32 / 65535.0
    }
    /// Returns the number of pixels blasted away (0 = missed the bastion).
    fn hit(&mut self, p: Vec2, rad: f32) -> usize {
        let lo = self.origin - Vec2::splat(rad);
        let hi = self.origin + vec2(BW, BH) + Vec2::splat(rad);
        if p.x < lo.x || p.y < lo.y || p.x > hi.x || p.y > hi.y {
            return 0;
        }
        // any solid material near the impact point?
        let probe = rad * 0.55;
        let mut solid = false;
        for (dx, dy) in [(0.0, 0.0), (probe, 0.0), (-probe, 0.0), (0.0, probe), (0.0, -probe)] {
            if self.alpha_at(p + vec2(dx, dy)) > 100 {
                solid = true;
                break;
            }
        }
        if !solid {
            return 0;
        }
        self.carve(p, rad)
    }
    fn carve(&mut self, p: Vec2, rad: f32) -> usize {
        let k = self.k();
        let (w, h) = (self.img.width as i32, self.img.height as i32);
        let c = (p - self.origin) * k;
        let reach = ((rad + 3.5) * k * 1.4) as i32;
        let (a, b, cph) = (self.rnd() * 6.28, self.rnd() * 6.28, self.rnd() * 6.28);
        let mut removed = 0;
        for y in (c.y as i32 - reach).max(0)..(c.y as i32 + reach).min(h) {
            for x in (c.x as i32 - reach).max(0)..(c.x as i32 + reach).min(w) {
                let i = (y * w + x) as usize * 4;
                if self.img.bytes[i + 3] == 0 {
                    continue;
                }
                let d = vec2(x as f32 - c.x, y as f32 - c.y) / k;
                let th = d.y.atan2(d.x);
                let edge = rad * (1.0 + 0.28 * (3.0 * th + a).sin() + 0.14 * (7.0 * th + b).sin() + 0.08 * (13.0 * th + cph).sin());
                let dist = d.length();
                if dist < edge {
                    self.img.bytes[i + 3] = 0;
                    removed += 1;
                } else if dist < edge + 1.8 {
                    if self.rnd() < 0.4 {
                        self.img.bytes[i + 3] = 0; // crumbly, spattered edge
                        removed += 1;
                    } else {
                        self.hot.push((i, 1.0));
                    }
                } else if dist < edge + 4.0 {
                    // scorch, fading with distance
                    let s = 0.45 + 0.55 * ((dist - edge - 1.8) / 2.2);
                    for ch in 0..3 {
                        self.img.bytes[i + ch] = (self.img.bytes[i + ch] as f32 * s) as u8;
                    }
                }
            }
        }
        self.dirty = true;
        removed
    }
    /// Cool molten rims toward scorched metal and upload changes.
    fn update(&mut self, dt: f32) {
        if !self.hot.is_empty() {
            for (i, t) in self.hot.iter_mut() {
                *t -= dt * 0.8;
                let heat = t.max(0.0);
                let base = [self.base[*i] as f32, self.base[*i + 1] as f32, self.base[*i + 2] as f32];
                let scorch = [base[0] * 0.28, base[1] * 0.22, base[2] * 0.25];
                // white-hot -> orange -> dull red -> scorched metal
                let glow = [255.0, 90.0 + 160.0 * heat * heat, 30.0 + 200.0 * heat.powi(4)];
                let m = (heat * 1.3).min(1.0);
                for ch in 0..3 {
                    self.img.bytes[*i + ch] = (scorch[ch] + (glow[ch] - scorch[ch]) * m) as u8;
                }
            }
            self.hot.retain(|h| h.1 > 0.0);
            self.dirty = true;
        }
        if self.dirty {
            self.tex.update(&self.img);
            self.dirty = false;
        }
    }
}

struct Boss {
    pos: Vec2,
    hp: i32,
    max_hp: i32,
    t: f32,
    plates: Vec<i32>,
    pods: [i32; 2],
    burst_t: f32,
    spiral_t: f32,
    spiral_a: f32,
    pod_t: f32,
    spawn_t: f32,
    flash: f32,
    dying: f32,
    entering: bool,
    shown: f32,
    hint: f32,
    deflects: i32,
}

impl Boss {
    fn plate_pos(&self, i: usize) -> Vec2 {
        let n = self.plates.len() as f32;
        let a = self.t * 0.7 + i as f32 * TAU / n;
        self.core() + vec2(a.cos(), a.sin()) * 78.0
    }
    fn plate_ang(&self, i: usize) -> f32 {
        let n = self.plates.len() as f32;
        self.t * 0.7 + i as f32 * TAU / n + PI / 2.0
    }
    fn pod_pos(&self, i: usize) -> Vec2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        self.pos + vec2(s * 112.0, 18.0 + (self.t * 2.0 + i as f32).sin() * 6.0)
    }
    fn core(&self) -> Vec2 {
        self.pos + vec2(0.0, 6.0)
    }
}

struct Star {
    p: Vec2,
    z: f32,
    tw: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Attract,
    Play,
    Continue,
    GameOver,
    Initials,
    Operator,
}

#[derive(Clone, Copy, PartialEq)]
enum OpPage {
    Main,
    Input,
    Books,
    Update,
}

const OP_ITEMS: [&str; 25] = [
    "LIVES", "BONUS LIFE", "DIFFICULTY", "ENEMY SPEED", "ENEMY FIRE RATE", "POWER-UP DROPS",
    "HYPERWARP", "CONTINUE", "GAME MODE", "START STAGE", "ATTRACT SOUND", "MUSIC VOLUME",
    "SFX VOLUME", "CRT EFFECT", "FULLSCREEN", "ORBIT CONTROL", "SHOT MODE", "SOUND TEST", "INPUT TEST", "BOOKKEEPING",
    "RESET HIGH SCORES", "FACTORY DEFAULTS", "FPS COUNTER", "SOFTWARE UPDATE", "SAVE AND EXIT",
];
const SOUND_NAMES: [&str; 14] = [
    "SHOT", "ENEMY SHOT", "EXPLOSION", "BIG EXPLOSION", "PLAYER DOWN", "DIVE", "POWER-UP",
    "EXTRA LIFE", "HIT", "SAUCER", "START JINGLE", "HYPERWARP", "NOVA", "STAGE CLEAR",
];

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Intro,
    Active,
    Clear,
    Warp,
}

pub struct Game {
    pub art: Art,
    pub sfx: Sfx,
    scores: Scores,
    pub fx: Fx,
    scene: Scene,
    scene_t: f32,
    t: f32,
    pub paused: bool,
    score: u32,
    lives: i32,
    stage: u32,
    next_life: u32,
    mode: Mode,
    phase: Phase,
    phase_t: f32,
    stage_t: f32,
    player: Player,
    shots: Vec<Shot>,
    eshots: Vec<EShot>,
    enemies: Vec<Enemy>,
    caps: Vec<Cap>,
    barriers: Vec<Barrier>,
    boss: Option<Boss>,
    slots: Vec<Vec2>,
    slots_world: Vec<Vec2>,
    form_t: f32,
    breathe: f32,
    dive_t: f32,
    siege_origin: Vec2,
    siege_start_y: f32,
    siege_dir: f32,
    siege_step_t: f32,
    siege_step_i: usize,
    siege_fire_t: f32,
    siege_total: usize,
    ufo_t: f32,
    ring_rot: f32,
    lunge_t: f32,
    g_hits: u32,
    g_total: u32,
    bonus: u32,
    chain: u32,
    chain_t: f32,
    nova: f32,
    nova_wave: Option<(Vec2, f32)>,
    warp_pending: bool,
    hitstop: f32,
    scroll: f32,
    warp_speed: f32,
    stars: Vec<Star>,
    initials: [u8; 3],
    ini_pos: usize,
    pub god: bool,
    pub debug_log: bool,
    drops_left: u32,
    tractor_t: f32,
    wings: Vec<Kind>,
    freeze_t: f32,
    colony: f32,
    comets_left: u32,
    comet_t: f32,
    raider_t: f32,
    hits_taken: u32,
    pub settings: Settings,
    credits: u32,
    op_sel: usize,
    op_page: OpPage,
    op_sound: usize,
    op_confirm: Option<usize>,
    op_note: String,
    /// checks GitHub for a newer version, only when the operator asks (Software Update)
    pub updater: crate::update::Updater,
    /// set when an installed update needs the game to close and start again
    pub quit: bool,
    service_t: f32,
    continue_t: f32,
    pub input_view: (f32, f32, bool, String, Vec<String>, Option<String>),
    pub rumble: Vec<(f32, f32, u32)>,
    pub pad_name: Option<String>,
}


fn mode_for(stage: u32) -> Mode {
    match (stage - 1) % 7 {
        0 | 4 => Mode::Swarm,
        1 => Mode::Siege,
        2 => Mode::Orbit,
        3 => Mode::Comet,
        5 => Mode::Gauntlet,
        _ => Mode::Boss,
    }
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Swarm => "SWARM",
        Mode::Siege => "SIEGE",
        Mode::Orbit => "ORBIT",
        Mode::Comet => "COMET STORM",
        Mode::Gauntlet => "BONUS GAUNTLET",
        Mode::Boss => "WARNING: HIVE QUEEN",
    }
}

/// Where captured wingman `i` flies relative to the player.
fn wing_pos(mode: Mode, pos: Vec2, ang: f32, i: usize) -> Vec2 {
    if mode == Mode::Orbit {
        polar(ORBIT_R, ang + [-0.17, 0.17, -0.34][i.min(2)])
    } else {
        let flip = if pos.x < 120.0 { -1.0 } else { 1.0 };
        let off = [vec2(-46.0, 8.0), vec2(46.0, 8.0), vec2(-92.0 * flip, 16.0)][i.min(2)];
        let w = pos + off;
        vec2(w.x.clamp(22.0, W - 22.0), w.y)
    }
}

fn wrap(a: f32) -> f32 {
    let mut a = (a + PI).rem_euclid(TAU) - PI;
    if a < -PI {
        a += TAU;
    }
    a
}

fn polar(r: f32, th: f32) -> Vec2 {
    CEN + vec2(th.cos(), th.sin()) * r
}

fn aim(from: Vec2, to: Vec2, speed: f32, spread: f32) -> Vec2 {
    let d = (to - from).normalize_or_zero();
    let d = if d == Vec2::ZERO { vec2(0.0, 1.0) } else { d };
    let a = gen_range(-spread, spread);
    let (s, c) = a.sin_cos();
    vec2(d.x * c - d.y * s, d.x * s + d.y * c) * speed
}

fn with_a(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

impl Game {
    pub fn new(art: Art, sfx: Sfx) -> Game {
        let stars = (0..150)
            .map(|_| Star { p: vec2(gen_range(0.0, W), gen_range(0.0, H)), z: gen_range(0.15, 1.0), tw: gen_range(0.0, 6.28) })
            .collect();
        Game {
            art,
            sfx,
            scores: Scores::load(),
            fx: Fx::default(),
            scene: Scene::Attract,
            scene_t: 0.0,
            t: 0.0,
            paused: false,
            score: 0,
            lives: 3,
            stage: 1,
            next_life: 30000,
            mode: Mode::Swarm,
            phase: Phase::Intro,
            phase_t: 0.0,
            stage_t: 0.0,
            player: Player {
                pos: vec2(300.0, PY),
                x: 300.0,
                vx: 0.0,
                ang: PI / 2.0,
                va: 0.0,
                alive: true,
                respawn: 0.0,
                invuln: 0.0,
                cd: 0.0,
                weapon: Weapon::Single,
                shield: false,
                weapon_t: 0.0,
                bank: 0.0,
                y: PY,
                vy: 0.0,
            },
            shots: vec![],
            eshots: vec![],
            enemies: vec![],
            caps: vec![],
            barriers: vec![],
            boss: None,
            slots: vec![],
            slots_world: vec![],
            form_t: 0.0,
            breathe: 0.0,
            dive_t: 3.0,
            siege_origin: Vec2::ZERO,
            siege_start_y: 150.0,
            siege_dir: 1.0,
            siege_step_t: 0.0,
            siege_step_i: 0,
            siege_fire_t: 1.0,
            siege_total: 1,
            ufo_t: 12.0,
            ring_rot: 0.0,
            lunge_t: 3.0,
            g_hits: 0,
            g_total: 0,
            bonus: 0,
            chain: 0,
            chain_t: 0.0,
            nova: 0.0,
            nova_wave: None,
            warp_pending: false,
            hitstop: 0.0,
            scroll: 0.0,
            warp_speed: 0.0,
            stars,
            initials: [b'A', b'A', b'A'],
            ini_pos: 0,
            god: false,
            debug_log: false,
            drops_left: 0,
            tractor_t: 0.0,
            wings: vec![],
            freeze_t: 0.0,
            colony: 0.0,
            comets_left: 0,
            comet_t: 0.0,
            raider_t: 0.0,
            hits_taken: 0,
            settings: Settings::load(),
            credits: 0,
            op_sel: 0,
            op_page: OpPage::Main,
            op_sound: 0,
            op_confirm: None,
            op_note: String::new(),
            updater: crate::update::Updater::new(),
            quit: false,
            service_t: 0.0,
            continue_t: 0.0,
            input_view: (0.0, 0.0, false, String::new(), vec![], None),
            rumble: vec![],
            pad_name: None,
        }
    }

    fn d(&self) -> f32 {
        ((self.stage.saturating_sub(1)) as f32 + self.settings.diff_offset()).max(0.0)
    }

    pub fn crt(&self) -> bool {
        self.settings.crt
    }

    /// Esc key: back out of menus, pause, or (from attract / paused) quit. Returns true to quit.
    pub fn escape(&mut self) -> bool {
        match self.scene {
            Scene::Operator => {
                self.op_back();
                false
            }
            Scene::Play if self.paused => true,
            Scene::Play => {
                self.paused = true;
                false
            }
            Scene::Attract => true,
            _ => {
                self.scene = Scene::Attract;
                self.scene_t = 0.0;
                false
            }
        }
    }

    pub fn shake(&self) -> Vec2 {
        let s = self.fx.shake;
        vec2((self.t * 91.0).sin(), (self.t * 77.0).cos()) * s
    }

    // ───────────────────────── flow ─────────────────────────

    pub fn start_game(&mut self, stage: u32) {
        self.sfx.play(&self.sfx.blip, 0.6);
        self.score = 0;
        self.lives = self.settings.lives - 1;
        self.next_life = settings::BONUS[self.settings.bonus].1;
        self.stage = stage.max(1);
        self.settings.games += 1;
        self.settings.save();
        self.paused = false;
        self.player.weapon = Weapon::Single;
        self.wings.clear();
        self.player.shield = false;
        self.player.alive = true;
        self.player.x = 300.0;
        self.player.pos = vec2(300.0, PY);
        self.nova = 0.0;
        self.chain = 0;
        self.warp_pending = false;
        self.scene = Scene::Play;
        self.scene_t = 0.0;
        self.fx.clear();
        self.sfx.play(&self.sfx.start, 0.8);
        self.begin_stage();
    }

    fn begin_stage(&mut self) {
        self.mode = mode_for(self.stage);
        self.phase = Phase::Intro;
        self.phase_t = 0.0;
        self.stage_t = 0.0;
        self.enemies.clear();
        self.eshots.clear();
        self.shots.clear();
        self.caps.clear();
        self.barriers.clear();
        self.boss = None;
        self.sfx.stop(&self.sfx.ufo);
        self.form_t = 0.0;
        self.breathe = 0.0;
        let d = self.d();
        self.dive_t = (3.0 - d * 0.1).max(1.2);
        self.drops_left = 2;
        self.tractor_t = 0.0;
        self.freeze_t = 0.0;
        self.player.y = PY;
        self.player.vy = 0.0;
        self.g_hits = 0;
        self.g_total = 0;
        self.bonus = 0;
        if self.mode == Mode::Orbit {
            let rel = ((self.player.x - CEN.x) / ORBIT_R).clamp(-1.0, 1.0);
            self.player.ang = rel.acos();
            self.player.va = 0.0;
        } else {
            self.player.x = self.player.pos.x.clamp(30.0, W - 30.0);
        }
        match self.mode {
            Mode::Swarm => self.setup_swarm(),
            Mode::Siege => self.setup_siege(),
            Mode::Orbit => self.setup_orbit(),
            Mode::Comet => self.setup_comet(),
            Mode::Gauntlet => self.setup_gauntlet(),
            Mode::Boss => self.setup_boss(),
        }
    }

    fn setup_swarm(&mut self) {
        let d = self.d();
        // formation layout: (column offset, row)
        let mut layout: Vec<(Kind, f32, f32)> = vec![];
        for c in 0..4 {
            layout.push((Kind::Warden, c as f32 - 1.5, 0.0));
        }
        for r in 1..3 {
            for c in 0..8 {
                layout.push((Kind::Stinger, c as f32 - 3.5, r as f32));
            }
        }
        for r in 3..6 {
            for c in 0..10 {
                layout.push((Kind::Drone, c as f32 - 4.5, r as f32));
            }
        }
        self.slots = layout.iter().map(|l| vec2(l.1, l.2)).collect();
        let a = [v2(250.0, -30.0), v2(250.0, 160.0), v2(530.0, 220.0), v2(480.0, 380.0), v2(430.0, 540.0), v2(140.0, 520.0), v2(200.0, 330.0)];
        let b = [v2(-30.0, 640.0), v2(160.0, 600.0), v2(430.0, 560.0), v2(450.0, 400.0), v2(470.0, 240.0), v2(240.0, 200.0), v2(250.0, 300.0)];
        let paths = [Path::new(&a), Path::new(&mirror(&a, W)), Path::new(&b), Path::new(&mirror(&b, W))];
        // groups of 8 in a slightly shuffled order so formation fills from mixed rows
        let order: Vec<usize> = {
            let mut o: Vec<usize> = (0..layout.len()).collect();
            // wardens+top stingers first, drones last (like a hive filling up)
            o.sort_by_key(|&i| (layout[i].2 as i32, i % 2));
            o
        };
        let n_carriers = 2;
        let mut carriers = 0;
        for (k, chunk) in order.chunks(8).enumerate() {
            let path = &paths[k % 4];
            for (j, &i) in chunk.iter().enumerate() {
                let mut e = Enemy::new(layout[i].0, i);
                e.path = Some(path.clone());
                e.delay = 1.4 + k as f32 * 2.1 + j as f32 * 0.14;
                e.speed = 380.0 + d * 12.0;
                if e.kind == Kind::Drone && carriers < n_carriers && gen_range(0, 6) == 0 {
                    e.carrier = true;
                    carriers += 1;
                }
                e.fire_cd = gen_range(0.6, 2.5);
                e.shots = if gen_range(0.0, 1.0) < 0.35 + d * 0.05 { 1 } else { 0 };
                self.enemies.push(e);
            }
        }
    }

    fn setup_siege(&mut self) {
        let d = self.d();
        self.siege_start_y = 120.0 + (d * 6.0).min(60.0);
        self.siege_origin = vec2(70.0, self.siege_start_y);
        self.siege_dir = 1.0;
        self.siege_step_t = 0.5;
        self.siege_fire_t = 2.0;
        self.ufo_t = gen_range(10.0, 16.0);
        self.slots.clear();
        for r in 0..6 {
            for c in 0..11 {
                let kind = match r {
                    0 => Kind::Warden,
                    1..=3 => Kind::Stinger,
                    _ => Kind::Drone,
                };
                let i = self.slots.len();
                self.slots.push(vec2(c as f32, r as f32));
                let mut e = Enemy::new(kind, i);
                e.st = St::Siege;
                e.pos = vec2(70.0 + c as f32 * 46.0, -60.0 - (5 - r) as f32 * 30.0);
                e.delay = 0.6 + (5 - r) as f32 * 0.12 + c as f32 * 0.03;
                if (1..=3).contains(&r) && gen_range(0.0, 1.0) < (0.12 + d * 0.03).min(0.5) {
                    e.split = true;
                }
                if r == 5 && (c == 2 || c == 8) {
                    e.carrier = true;
                }
                self.enemies.push(e);
            }
        }
        self.siege_total = self.enemies.len();
        for i in 0..4 {
            self.barriers.push(Barrier::new(105.0 + i as f32 * 130.0, 600.0, &self.art.bunker, 1234 + i * 977));
        }
    }

    fn setup_orbit(&mut self) {
        // three rings of slots: (radius, base angle)
        self.slots.clear();
        for (r, n) in [(95.0, 8), (145.0, 10), (195.0, 12), (240.0, 10)] {
            for j in 0..n {
                self.slots.push(vec2(r, j as f32 * TAU / n as f32));
            }
        }
        let kinds = [Kind::Drone, Kind::Stinger, Kind::Drone, Kind::Warden];
        let mut slot = 0;
        for w in 0..4 {
            let n = 10;
            for j in 0..n {
                let kind = if w == 3 && j % 2 == 1 { Kind::Stinger } else { kinds[w] };
                let mut e = Enemy::new(kind, slot % 40);
                slot += 1;
                e.delay = 1.8 + w as f32 * 4.2 + j as f32 * 0.12;
                e.th = j as f32 * TAU / n as f32 + w as f32 * 0.4;
                e.r = 2.0;
                e.carrier = w == 2 && j == 0;
                self.enemies.push(e);
            }
        }
        self.lunge_t = 6.0;
    }

    fn setup_comet(&mut self) {
        let d = self.d();
        self.colony = 0.0;
        self.comets_left = 7 + (d as u32 / 2).min(7);
        self.comet_t = 1.2;
        self.raider_t = 5.0;
    }

    fn spawn_comet(&mut self, pos: Vec2, vel: Vec2, tier: i32) {
        let mut e = Enemy::new(Kind::Comet, 0);
        e.st = St::Drift;
        e.pos = pos;
        e.prev = pos;
        e.vel = vel;
        e.r = tier as f32;
        e.hp = [0, 1, 2, 4][tier as usize];
        e.scale = [0.0, 0.45, 0.7, 1.0][tier as usize];
        e.th = gen_range(-1.5, 1.5); // spin
        e.face = gen_range(0.0, TAU);
        self.enemies.push(e);
    }

    fn comet_ai(&mut self, dt: f32) {
        let d = self.d();
        if self.phase == Phase::Active {
            self.comet_t -= dt;
            if self.comet_t <= 0.0 && self.comets_left > 0 {
                self.comets_left -= 1;
                self.comet_t = (3.0 - d * 0.08).max(1.6) * gen_range(0.75, 1.25);
                let x = gen_range(70.0, W - 70.0);
                let vel = vec2(gen_range(-45.0, 45.0) - (x - 300.0) * 0.08, (70.0 + d * 5.0 + gen_range(0.0, 35.0)) * self.settings.speed_mul());
                self.spawn_comet(vec2(x, -60.0), vel, 3);
            }
            // raiders ride in with the storm and shoot
            self.raider_t -= dt;
            if self.raider_t <= 0.0 && self.comets_left > 0 {
                self.raider_t = (6.0 - d * 0.15).max(3.0) * gen_range(0.7, 1.3);
                let n = 2 + (d as usize / 6).min(1);
                let left = gen_range(0, 2) == 0;
                for j in 0..n {
                    let mut e = Enemy::new(Kind::Stinger, 0);
                    e.st = St::Drift;
                    e.pos = vec2(if left { -30.0 - j as f32 * 40.0 } else { W + 30.0 + j as f32 * 40.0 }, 140.0 + j as f32 * 30.0);
                    e.prev = e.pos;
                    e.vel = vec2(if left { 150.0 } else { -150.0 }, 70.0 + d * 4.0);
                    e.shots = 2;
                    e.fire_cd = gen_range(0.5, 1.5);
                    self.enemies.push(e);
                }
            }
        }
        // comets reaching the colony
        let mut dmg = 0.0;
        for e in &mut self.enemies {
            if e.kind == Kind::Comet && e.pos.y > H + 20.0 && !e.dead {
                e.dead = true;
                dmg += [0.0, 5.0, 8.0, 14.0][e.r as usize];
            }
        }
        if dmg > 0.0 {
            self.colony += dmg;
            self.fx.shake = self.fx.shake.max(7.0);
            self.sfx.play(&self.sfx.big_boom, 0.5);
            self.rumble.push((0.5, 0.3, 250));
            self.fx.popup(vec2(300.0, H - 90.0), "COLONY HIT!".into(), RED);
            if self.colony >= 100.0 {
                self.colony = 0.0;
                self.fx.popup(vec2(300.0, 400.0), "COLONY LOST".into(), RED);
                self.player.shield = false;
                self.player.invuln = 0.0;
                if self.player.alive {
                    self.kill_player();
                }
            }
        }
    }

    fn setup_gauntlet(&mut self) {
        let t1 = [v2(-40.0, 150.0), v2(200.0, 150.0), v2(250.0, 450.0), v2(300.0, 450.0), v2(350.0, 450.0), v2(400.0, 150.0), v2(640.0, 150.0)];
        let t2 = [v2(300.0, -40.0), v2(300.0, 300.0), v2(80.0, 350.0), v2(100.0, 500.0), v2(120.0, 650.0), v2(500.0, 650.0), v2(640.0, 480.0)];
        let t3 = [v2(-40.0, 520.0), v2(150.0, 300.0), v2(450.0, 300.0), v2(300.0, 200.0), v2(150.0, 100.0), v2(450.0, 100.0), v2(640.0, -40.0)];
        let t4 = [v2(640.0, 300.0), v2(400.0, 300.0), v2(180.0, 520.0), v2(200.0, 350.0), v2(220.0, 180.0), v2(460.0, 260.0), v2(-40.0, 460.0)];
        let paths = [Path::new(&t1), Path::new(&t2), Path::new(&t3), Path::new(&t4), Path::new(&mirror(&t1, W))];
        let kinds = [Kind::Drone, Kind::Stinger, Kind::Warden, Kind::Stinger, Kind::Drone];
        for (g, p) in paths.iter().enumerate() {
            for j in 0..8 {
                let mut e = Enemy::new(kinds[g], 0);
                e.hp = 1;
                e.path = Some(p.clone());
                e.st = St::Wait;
                e.delay = 1.8 + g as f32 * 3.2 + j as f32 * 0.16;
                e.speed = 340.0;
                e.escort = true; // flies straight through, never homes
                self.enemies.push(e);
            }
        }
        self.g_total = self.enemies.len() as u32;
    }

    fn setup_boss(&mut self) {
        let d = self.d();
        let cycle = (self.stage - 1) / 7;
        let hp = 90 + (d * 5.0) as i32;
        self.boss = Some(Boss {
            pos: vec2(300.0, -170.0),
            hp,
            max_hp: hp,
            t: 0.0,
            plates: vec![3 + cycle as i32; 10],
            pods: [14 + cycle as i32 * 4; 2],
            burst_t: 3.0,
            spiral_t: 0.0,
            spiral_a: 0.0,
            pod_t: 2.0,
            spawn_t: 6.0,
            flash: 0.0,
            dying: 0.0,
            entering: true,
            shown: hp as f32,
            hint: 0.0,
            deflects: 0,
        });
    }

    fn next_stage(&mut self) {
        self.stage += 1;
        self.begin_stage();
    }

    // ───────────────────────── update ─────────────────────────

    pub fn update(&mut self, dt: f32, inp: &Input) {
        self.t += dt;
        self.scene_t += dt;
        self.input_view = (inp.stick.0, inp.stick.1, inp.fire, inp.last_input.clone(), inp.held.clone(), inp.pad_name.clone());
        self.sfx.sfx_gain = self.settings.sfx_vol as f32 / 10.0;
        self.sfx.music_gain = self.settings.music_vol as f32 / 10.0;
        // hidden operator menu: F2/F9, or hold Back+Start for 3 seconds
        self.service_t = if inp.service_hold { self.service_t + dt } else { 0.0 };
        if self.scene != Scene::Operator && (inp.service_pressed || self.service_t > 3.0) {
            self.enter_operator();
            return;
        }
        if self.scene != Scene::Operator && self.service_t > 0.0 {
            // holding Back+Start: freeze everything while the hold completes
            return;
        }
        if self.scene == Scene::Operator {
            self.update_operator(inp);
            return;
        }
        if inp.coin_pressed && self.settings.coin_mode {
            self.credits = (self.credits + 1).min(9);
            self.settings.coins += 1;
            self.sfx.play(&self.sfx.blip, 0.7);
        }
        if inp.mute_pressed {
            self.sfx.toggle_mute();
        }
        if self.scene == Scene::Play || self.scene == Scene::Continue {
            self.settings.play_secs += dt as f64;
        }
        if self.scene == Scene::Play && (inp.pause_pressed || inp.start_pressed) {
            self.paused = !self.paused;
        }
        if self.paused {
            self.sfx.music(Some(if self.mode == Mode::Boss { Track::Boss } else { Track::Play }), 0.2, dt);
            return;
        }
        if self.hitstop > 0.0 {
            self.hitstop -= dt;
            self.fx.update(dt * 0.15);
            return;
        }
        self.update_bg(dt);
        self.fx.update(dt);
        match self.scene {
            Scene::Attract => {
                if inp.start_pressed || inp.fire_pressed {
                    if !self.settings.coin_mode {
                        self.start_game(self.settings.start_stage);
                    } else if self.credits > 0 {
                        self.credits -= 1;
                        self.start_game(self.settings.start_stage);
                    }
                }
            }
            Scene::Continue => {
                self.update_world(dt);
                self.continue_t -= dt * if inp.fire_pressed { 6.0 } else { 1.0 };
                let paid = !self.settings.coin_mode || self.credits > 0;
                if inp.start_pressed && paid {
                    if self.settings.coin_mode {
                        self.credits -= 1;
                    }
                    self.settings.continues_used += 1;
                    self.lives = self.settings.lives - 1;
                    self.player.alive = true;
                    self.player.invuln = 3.0;
                    self.scene = Scene::Play;
                    self.sfx.play(&self.sfx.start, 0.7);
                } else if self.continue_t <= 0.0 {
                    self.scene = Scene::GameOver;
                    self.scene_t = 0.0;
                }
            }
            Scene::Operator => {}
            Scene::Play => self.update_play(dt, inp),
            Scene::GameOver => {
                self.update_world(dt);
                if self.scene_t > 4.5 || (self.scene_t > 1.5 && inp.start_pressed) {
                    if self.scores.qualifies(self.score) {
                        self.scene = Scene::Initials;
                        self.initials = [b'A', b'A', b'A'];
                        self.ini_pos = 0;
                    } else {
                        self.scene = Scene::Attract;
                    }
                    self.scene_t = 0.0;
                }
            }
            Scene::Initials => self.update_initials(inp),
        }
        let vol = match self.scene {
            Scene::Play => 0.6,
            _ => 0.55,
        };
        let demo = self.scene == Scene::Attract || self.scene == Scene::Initials;
        let track = if demo {
            if self.settings.demo_sound { Some(Track::Attract) } else { None }
        } else if self.mode == Mode::Boss && self.scene == Scene::Play {
            Some(Track::Boss)
        } else {
            Some(Track::Play)
        };
        let vol = if self.paused { vol * 0.4 } else { vol };
        self.sfx.music(track, vol, dt);
    }

    fn update_initials(&mut self, inp: &Input) {
        let abc = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.-";
        let idx = abc.iter().position(|&c| c == self.initials[self.ini_pos]).unwrap_or(0) as i32;
        let n = abc.len() as i32;
        if inp.up_pressed {
            self.initials[self.ini_pos] = abc[((idx + 1).rem_euclid(n)) as usize];
            self.sfx.play(&self.sfx.hit, 0.4);
        }
        if inp.down_pressed {
            self.initials[self.ini_pos] = abc[((idx - 1).rem_euclid(n)) as usize];
            self.sfx.play(&self.sfx.hit, 0.4);
        }
        if (inp.left_pressed || inp.nova_pressed) && self.ini_pos > 0 {
            self.ini_pos -= 1;
        }
        if inp.right_pressed || inp.fire_pressed || inp.start_pressed {
            self.sfx.play(&self.sfx.blip, 0.5);
            if self.ini_pos == 2 {
                let name = String::from_utf8_lossy(&self.initials).to_string();
                self.scores.insert(name, self.score);
                self.scene = Scene::Attract;
                self.scene_t = 3.5 * 7.0; // jump straight to the high-score page
            } else {
                self.ini_pos += 1;
            }
        }
    }

    fn update_bg(&mut self, dt: f32) {
        let target = if self.scene == Scene::Play && self.phase == Phase::Warp { 1.0 } else { 0.0 };
        self.warp_speed += (target - self.warp_speed) * (1.0 - (-dt * 2.0).exp());
        let speed = 40.0 + self.warp_speed * 1400.0;
        self.scroll += speed * dt;
        let orbit = self.scene == Scene::Play && self.mode == Mode::Orbit;
        for s in &mut self.stars {
            if orbit {
                let d = s.p - CEN;
                let r = d.length().max(1.0);
                let nr = r + (r * 0.9 + 25.0) * s.z * dt;
                s.p = CEN + d / r * nr;
                if nr > 560.0 {
                    let a = gen_range(0.0, TAU);
                    s.p = CEN + vec2(a.cos(), a.sin()) * gen_range(4.0, 40.0);
                }
            } else {
                s.p.y += speed * (0.25 + s.z * 1.2) * dt;
                if s.p.y > H + 20.0 {
                    s.p.y -= H + 40.0;
                    s.p.x = gen_range(0.0, W);
                }
            }
        }
    }

    fn update_play(&mut self, dt: f32, inp: &Input) {
        self.phase_t += dt;
        self.stage_t += dt;
        match self.phase {
            Phase::Intro => {
                if self.phase_t > 2.4 {
                    self.phase = Phase::Active;
                    self.phase_t = 0.0;
                }
            }
            Phase::Clear => {
                if self.phase_t > 2.8 {
                    if self.warp_pending {
                        self.warp_pending = false;
                        self.phase = Phase::Warp;
                        self.phase_t = 0.0;
                        self.sfx.play(&self.sfx.warp, 0.8);
                    } else {
                        self.next_stage();
                    }
                }
            }
            Phase::Warp => {
                if self.phase_t > 2.8 {
                    self.add_score(5000, false);
                    self.stage += 2;
                    self.next_stage();
                }
            }
            Phase::Active => {}
        }

        self.update_player(dt, inp);
        self.update_world(dt);

        // stage complete?
        if self.phase == Phase::Active {
            let left = self.enemies.iter().any(|e| e.kind != Kind::Saucer);
            if !left && self.boss.is_none() && !(self.mode == Mode::Comet && self.comets_left > 0) {
                if self.debug_log {
                    println!("STAGE {:02} {:?} time {:.1}s would-be-hits {}", self.stage, self.mode, self.stage_t, self.hits_taken);
                }
                self.hits_taken = 0;
                self.phase = Phase::Clear;
                self.phase_t = 0.0;
                if self.mode == Mode::Gauntlet {
                    self.bonus = if self.g_hits == self.g_total { 10000 } else { self.g_hits * 100 };
                    self.add_score(self.bonus, false);
                }
                self.sfx.play(&self.sfx.clear, 0.6);
                for e in &mut self.enemies {
                    e.dead = true;
                }
                self.sfx.stop(&self.sfx.ufo);
            }
        }
    }

    fn update_world(&mut self, dt: f32) {
        for b in &mut self.barriers {
            b.update(dt);
        }
        self.update_shots(dt);
        self.freeze_t = (self.freeze_t - dt).max(0.0);
        if self.freeze_t <= 0.0 {
            match self.mode {
                Mode::Swarm => self.swarm_ai(dt),
                Mode::Siege => self.siege_ai(dt),
                Mode::Orbit => self.orbit_ai(dt),
                Mode::Comet => self.comet_ai(dt),
                Mode::Gauntlet => {}
                Mode::Boss => self.boss_ai(dt),
            }
            self.move_enemies(dt);
        }
        self.update_tractor(dt);
        self.collide();
        self.update_caps(dt);
        self.update_nova(dt);
        self.chain_t -= dt;
        if self.chain_t <= 0.0 {
            self.chain = 0;
        }
        self.enemies.retain(|e| !e.dead);
    }

    fn update_tractor(&mut self, dt: f32) {
        if self.tractor_t <= 0.0 {
            return;
        }
        self.tractor_t -= dt;
        let p = &self.player;
        let (org, fwd) = if self.mode == Mode::Orbit { (p.pos, (CEN - p.pos).normalize_or_zero()) } else { (p.pos, vec2(0.0, -1.0)) };
        let active = p.alive && self.tractor_t > 0.0 && self.wings.len() < 3;
        let mut caught = vec![];
        for (i, e) in self.enemies.iter_mut().enumerate() {
            if e.dead || matches!(e.kind, Kind::Saucer | Kind::Comet) || e.st == St::Wait || (e.st == St::Siege && e.delay > 0.0) {
                continue;
            }
            if e.st == St::Pulled {
                if !active {
                    e.st = St::Drift;
                    e.vel = -fwd * 160.0;
                    continue;
                }
                e.pos += (org - e.pos).normalize_or_zero() * 300.0 * dt;
                e.face += dt * 9.0;
                if e.pos.distance(org) < 34.0 {
                    caught.push(i);
                }
                continue;
            }
            if !active {
                continue;
            }
            let rel = e.pos - org;
            let along = rel.dot(fwd);
            let across = (rel - fwd * along).length();
            if along > 20.0 && along < 320.0 && across < 18.0 + along * 0.12 {
                e.st = St::Pulled;
                e.shots = 0;
            }
        }
        for i in caught {
            if self.wings.len() >= 3 {
                break;
            }
            let e = &mut self.enemies[i];
            e.dead = true;
            let (k, pos, pts) = (e.kind, e.pos, e.points());
            self.wings.push(k);
            let got = self.add_score(pts * 2, false);
            self.fx.ring(pos, ORANGE, 90.0, 0.3);
            self.fx.popup(pos - vec2(0.0, 30.0), format!("CAPTURED {got}"), ORANGE);
            self.sfx.play(&self.sfx.power, 0.5);
            self.rumble.push((0.2, 0.5, 120));
        }
        if self.wings.len() >= 3 {
            self.tractor_t = self.tractor_t.min(0.3);
        }
    }

    fn update_player(&mut self, dt: f32, inp: &Input) {
        let p = &mut self.player;
        if !p.alive {
            p.respawn -= dt;
            if p.respawn <= 0.0 {
                if self.lives < 0 {
                    if self.scene == Scene::Play {
                        self.scene = if self.settings.continues { Scene::Continue } else { Scene::GameOver };
                        self.scene_t = 0.0;
                        self.continue_t = 10.0;
                        self.settings.save();
                    }
                } else {
                    p.alive = true;
                    p.invuln = 2.5;
                }
            }
            return;
        }
        p.invuln -= dt;
        // weapon upgrades are temporary: WIDE falls back to TWIN, TWIN to single
        if p.weapon != Weapon::Single && p.alive {
            p.weapon_t -= dt;
            if p.weapon_t <= 0.0 {
                p.weapon = if p.weapon == Weapon::Spread { Weapon::Twin } else { Weapon::Single };
                p.weapon_t = 12.0;
            }
        }
        let accel = 1.0 - (-dt * 16.0).exp();
        if self.mode == Mode::Orbit {
            // Direct aim (stick / D-pad / arrows with up-down): fly the short way round
            // to the point the stick points at. Otherwise left/right rotate.
            let target = if self.settings.orbit_direct && inp.aim != Vec2::ZERO {
                let goal = inp.aim.y.atan2(inp.aim.x);
                (wrap(goal - p.ang) * 9.0).clamp(-3.2, 3.2)
            } else {
                -inp.axis_x * 2.9
            };
            p.va += (target - p.va) * accel;
            p.ang = wrap(p.ang + p.va * dt);
            let goal = polar(ORBIT_R, p.ang);
            p.pos = p.pos.lerp(goal, 1.0 - (-dt * 18.0).exp());
            p.x = p.pos.x;
            p.bank += (p.va * 0.12 - p.bank) * accel;
        } else {
            let target = inp.axis_x * 400.0;
            p.vx += (target - p.vx) * accel;
            p.x = (p.x + p.vx * dt).clamp(28.0, W - 28.0);
            if p.x <= 28.0 || p.x >= W - 28.0 {
                p.vx = 0.0;
            }
            // free movement in the lower part of the screen
            let ymin = if self.mode == Mode::Siege { 690.0 } else { 560.0 };
            p.vy += (inp.axis_y * 330.0 - p.vy) * accel;
            p.y = (p.y + p.vy * dt).clamp(ymin, PY);
            if p.y <= ymin || p.y >= PY {
                p.vy = 0.0;
            }
            let goal = vec2(p.x, p.y);
            p.pos = p.pos.lerp(goal, 1.0 - (-dt * 18.0).exp());
            p.bank += (p.vx / 400.0 * 0.22 - p.bank) * accel;
        }

        // fire
        p.cd -= dt;
        let can_fire = self.phase != Phase::Warp;
        // ARCADE: a limited number of volleys on screen, tap to fire, slow repeat
        // when held (like the 80s cabinets). RAPID: modern auto-fire stream.
        let arcade = self.settings.arcade_shots;
        let per_volley = match p.weapon {
            Weapon::Single => 1,
            Weapon::Twin => 2,
            Weapon::Spread => 3,
        } + self.wings.len();
        let max_volleys = if self.mode == Mode::Orbit { 3 } else { 2 };
        let room = !arcade || self.shots.len() < per_volley * max_volleys;
        let want = if arcade {
            (inp.fire_pressed && p.cd <= 0.0) || (inp.fire && p.cd <= -0.18)
        } else {
            (inp.fire || inp.fire_pressed) && p.cd <= 0.0
        };
        if want && room && can_fire {
            p.cd = if arcade {
                0.07
            } else {
                match p.weapon {
                    Weapon::Single => 0.12,
                    Weapon::Twin => 0.13,
                    Weapon::Spread => 0.16,
                }
            };
            let (fwd, side) = if self.mode == Mode::Orbit {
                let f = (CEN - p.pos).normalize();
                (f, vec2(-f.y, f.x))
            } else {
                (vec2(0.0, -1.0), vec2(1.0, 0.0))
            };
            let orbit = self.mode == Mode::Orbit;
            let speed = if orbit { 720.0 } else { 960.0 };
            let nose = p.pos + fwd * 22.0;
            let mut fire = |off: f32, ang: f32| {
                let (s, c) = ang.sin_cos();
                let dir = vec2(fwd.x * c - fwd.y * s, fwd.x * s + fwd.y * c);
                self.shots.push(Shot { pos: nose + side * off, vel: dir * speed, orbit });
            };
            match p.weapon {
                Weapon::Single => fire(0.0, 0.0),
                Weapon::Twin => {
                    fire(-11.0, 0.0);
                    fire(11.0, 0.0);
                }
                Weapon::Spread => {
                    fire(0.0, 0.0);
                    fire(-8.0, -0.17);
                    fire(8.0, 0.17);
                }
            }
            for i in 0..self.wings.len() {
                let wp = wing_pos(self.mode, p.pos, p.ang, i);
                let wf = if orbit { (CEN - wp).normalize_or_zero() } else { fwd };
                self.shots.push(Shot { pos: wp + wf * 16.0, vel: wf * speed, orbit });
            }
            self.sfx.play(&self.sfx.shoot, 0.32);
        }

        if inp.nova_pressed && self.nova >= 1.0 && self.nova_wave.is_none() {
            self.nova = 0.0;
            self.nova_wave = Some((self.player.pos, 0.0));
            for e in &mut self.enemies {
                e.nova_hit = false;
            }
            self.fx.flash = 0.8;
            self.fx.shake = 10.0;
            self.sfx.play(&self.sfx.nova, 0.9);
            self.rumble.push((0.9, 0.6, 700));
        }
    }

    fn update_shots(&mut self, dt: f32) {
        for s in &mut self.shots {
            s.pos += s.vel * dt;
        }
        self.shots.retain(|s| {
            if s.orbit {
                s.pos.distance(CEN) > 26.0 && s.pos.x > -20.0 && s.pos.x < W + 20.0 && s.pos.y > -20.0 && s.pos.y < H + 20.0
            } else {
                s.pos.y > -30.0 && s.pos.x > -30.0 && s.pos.x < W + 30.0
            }
        });
        let frozen = if self.freeze_t > 0.0 { 0.0 } else { 1.0 };
        for s in &mut self.eshots {
            if s.orbit {
                s.vel *= (dt * 0.9).exp();
            }
            s.pos += s.vel * dt * frozen;
        }
        self.eshots.retain(|s| s.pos.y < H + 30.0 && s.pos.y > -40.0 && s.pos.x > -40.0 && s.pos.x < W + 40.0);
    }

    fn enemy_fire(&mut self, from: Vec2, big: bool) {
        let d = self.d();
        let fm = self.settings.fire_mul();
        if fm < 1.0 && gen_range(0.0, 1.0) > fm {
            return;
        }
        let base = if self.settings.arcade_shots { 4 + (d as usize / 2).min(8) } else { 7 + (d as usize).min(14) };
        let cap = (base as f32 * fm.max(1.0)) as usize;
        if self.eshots.len() >= cap || !self.player.alive {
            return;
        }
        if self.mode == Mode::Orbit {
            let out = (from - CEN).normalize_or_zero();
            let to_p = (self.player.pos - from).normalize_or_zero();
            let dir = (out * 0.35 + to_p * 0.65).normalize_or_zero();
            self.eshots.push(EShot { pos: from, vel: dir * (165.0 + d * 8.0), orbit: true, big });
        } else {
            let vel = aim(from, self.player.pos, 275.0 + d * 12.0, 0.06);
            self.eshots.push(EShot { pos: from, vel, orbit: false, big });
        }
        self.sfx.play(&self.sfx.eshoot, 0.22);
    }

    // ───────────────────────── mode AI ─────────────────────────

    fn swarm_ai(&mut self, dt: f32) {
        let d = self.d();
        self.form_t += dt;
        let all_in = self.enemies.iter().all(|e| !matches!(e.st, St::Wait | St::Enter));
        if all_in {
            self.breathe = (self.breathe + dt * 0.5).min(1.0);
        }
        let b = 1.0 + 0.07 * (self.form_t * 1.7).sin() * self.breathe;
        let sway = (self.form_t * 0.7).sin() * 34.0 * (1.0 - self.breathe * 0.6);
        let sw: Vec<Vec2> = self
            .slots
            .iter()
            .map(|s| vec2(300.0 + s.x * 46.0 * b + sway, 112.0 + s.y * 42.0 * (1.0 + (b - 1.0) * 0.6)))
            .collect();
        self.slots_world = sw;

        if all_in && self.phase == Phase::Active && self.player.alive {
            self.dive_t -= dt;
            let diving = self.enemies.iter().filter(|e| e.st == St::Dive).count();
            // as the hive thins out the survivors get desperate (Galaxian-style)
            let left = self.enemies.len();
            let frantic = if left <= 6 { 0.35 } else if left <= 14 { 0.65 } else { 1.0 };
            let cap = 3 + (d / 2.0) as usize + if left <= 14 { 2 } else { 0 };
            if self.dive_t <= 0.0 && diving < cap {
                self.dive_t = (2.2 - d * 0.13).max(0.6) * frantic * gen_range(0.7, 1.3);
                self.launch_dive();
            }
        }
        // formation stragglers fire occasionally in later stages
        if gen_range(0.0, 1.0) < dt * (0.12 + 0.08 * d).min(0.9) {
            let cands: Vec<Vec2> = self.enemies.iter().filter(|e| e.st == St::Form).map(|e| e.pos).collect();
            if !cands.is_empty() {
                let p = cands[gen_range(0, cands.len())];
                self.enemy_fire(p, false);
            }
        }
    }

    fn launch_dive(&mut self) {
        let form: Vec<usize> = (0..self.enemies.len()).filter(|&i| self.enemies[i].st == St::Form).collect();
        if form.is_empty() {
            return;
        }
        let lead = form[gen_range(0, form.len())];
        let mut group = vec![lead];
        if self.enemies[lead].kind == Kind::Warden {
            // grab up to two nearby stingers as escorts
            let lp = self.enemies[lead].pos;
            let mut near: Vec<usize> = form
                .iter()
                .copied()
                .filter(|&i| self.enemies[i].kind == Kind::Stinger && self.enemies[i].pos.distance(lp) < 110.0)
                .collect();
            near.sort_by(|&a, &b| {
                self.enemies[a].pos.distance(lp).partial_cmp(&self.enemies[b].pos.distance(lp)).unwrap()
            });
            group.extend(near.into_iter().take(2));
        }
        let d = self.d();
        let px = self.player.pos.x;
        let lead_pos = self.enemies[lead].pos;
        for (n, &i) in group.iter().enumerate() {
            let e = &mut self.enemies[i];
            let off = e.pos - lead_pos;
            let p = lead_pos;
            let s = if p.x < 300.0 { -1.0 } else { 1.0 };
            let tx = (px + gen_range(-50.0, 50.0)).clamp(60.0, W - 60.0);
            let zig = if e.kind == Kind::Stinger { 90.0 } else { 0.0 };
            let ctrl = [
                p,
                p + v2(s * 60.0, -70.0),
                p + v2(s * 140.0, 0.0),
                p + v2(s * 90.0, 110.0),
                p + v2(s * 40.0, 200.0),
                v2(tx + s * 80.0 + zig, 470.0),
                v2(tx, 590.0),
                v2(tx - s * 60.0 - zig, 700.0),
                v2(tx - s * 140.0, 820.0),
                v2(tx - s * 170.0, 880.0),
            ];
            let ctrl: Vec<Vec2> = ctrl.iter().map(|&c| c + off).collect();
            e.path = Some(Path::new(&ctrl));
            e.d = 0.0;
            e.st = St::Dive;
            e.speed = match e.kind {
                Kind::Warden => 260.0,
                Kind::Stinger => 330.0,
                _ => 300.0,
            } + d * 10.0;
            e.fire_cd = gen_range(0.4, 0.9) + n as f32 * 0.1;
            e.shots = 1 + (d / 3.0).min(2.0) as i32;
        }
        self.sfx.play(&self.sfx.dive, 0.35);
    }

    fn siege_ai(&mut self, dt: f32) {
        let d = self.d();
        let alive: Vec<usize> = (0..self.enemies.len())
            .filter(|&i| self.enemies[i].st == St::Siege && self.enemies[i].kind != Kind::Saucer)
            .collect();
        let frac = alive.len() as f32 / self.siege_total.max(1) as f32;
        if self.phase == Phase::Active {
            self.siege_step_t -= dt;
            if self.siege_step_t <= 0.0 && !alive.is_empty() {
                self.siege_step_t = 0.03 + 0.55 * frac / (1.0 + d * 0.07);
                let cols: Vec<f32> = alive.iter().map(|&i| self.slots[self.enemies[i].slot].x).collect();
                let minc = cols.iter().cloned().fold(f32::MAX, f32::min);
                let maxc = cols.iter().cloned().fold(f32::MIN, f32::max);
                let nx = self.siege_origin.x + 12.0 * self.siege_dir;
                if nx + minc * 46.0 < 26.0 || nx + maxc * 46.0 > W - 26.0 {
                    self.siege_origin.y += 20.0;
                    self.siege_dir = -self.siege_dir;
                } else {
                    self.siege_origin.x = nx;
                }
                let idx = self.siege_step_i % 4;
                self.sfx.play(&self.sfx.steps[idx], 0.5);
                self.siege_step_i += 1;
            }
            // column fire
            self.siege_fire_t -= dt;
            if self.siege_fire_t <= 0.0 && !alive.is_empty() {
                self.siege_fire_t = (0.85 - d * 0.05).max(0.25) * gen_range(0.6, 1.4) / self.settings.fire_mul();
                let pick = alive[gen_range(0, alive.len())];
                let col = self.slots[self.enemies[pick].slot].x;
                let bottom = alive
                    .iter()
                    .copied()
                    .filter(|&i| self.slots[self.enemies[i].slot].x == col)
                    .max_by(|&a, &b| self.slots[self.enemies[a].slot].y.partial_cmp(&self.slots[self.enemies[b].slot].y).unwrap());
                if let Some(b) = bottom {
                    let from = self.enemies[b].pos + v2(0.0, 14.0);
                    let cap = if self.settings.arcade_shots { 4 + (d as usize / 2).min(6) } else { 6 + (d as usize).min(10) };
                    if self.eshots.len() < cap && self.player.alive {
                        let vel = if self.enemies[b].kind == Kind::Stinger {
                            aim(from, self.player.pos, 260.0 + d * 10.0, 0.05)
                        } else {
                            v2(0.0, 250.0 + d * 10.0)
                        };
                        self.eshots.push(EShot { pos: from, vel, orbit: false, big: false });
                        self.sfx.play(&self.sfx.eshoot, 0.2);
                    }
                }
            }
            // kamikaze divers from the third cycle on
            if d >= 6.0 && gen_range(0.0, 1.0) < dt * 0.25 && !alive.is_empty() {
                let i = alive[gen_range(0, alive.len())];
                let p = self.enemies[i].pos;
                let tx = self.player.pos.x;
                let ctrl = [p, p + v2(0.0, -40.0), v2(tx, p.y + 80.0), v2(tx, 520.0), v2(tx, 700.0), v2(tx, 820.0), v2(tx, 880.0)];
                let e = &mut self.enemies[i];
                e.path = Some(Path::new(&ctrl));
                e.d = 0.0;
                e.st = St::Dive;
                e.speed = 320.0;
                e.shots = 1;
                e.fire_cd = 0.5;
                self.sfx.play(&self.sfx.dive, 0.3);
            }
            // saucer raid
            self.ufo_t -= dt;
            if self.ufo_t <= 0.0 {
                self.ufo_t = gen_range(14.0, 20.0);
                if !self.enemies.iter().any(|e| e.kind == Kind::Saucer) {
                    let left = gen_range(0, 2) == 0;
                    let mut e = Enemy::new(Kind::Saucer, 0);
                    e.st = St::Cross;
                    e.pos = v2(if left { -50.0 } else { W + 50.0 }, 82.0);
                    e.prev = e.pos;
                    e.vel = v2(if left { 130.0 } else { -130.0 }, 0.0);
                    e.carrier = true;
                    self.enemies.push(e);
                    self.sfx.loop_start(&self.sfx.ufo, 0.35);
                }
            }
        }
        let o = self.siege_origin;
        self.slots_world = self.slots.iter().map(|s| o + vec2(s.x * 46.0, s.y * 46.0)).collect();

        // invasion check / barrier erosion
        let mut invaded = false;
        for e in &self.enemies {
            if e.st == St::Siege && e.pos.y > PY - 40.0 {
                invaded = true;
            }
            if e.st == St::Siege {
                for b in &mut self.barriers {
                    b.hit(e.pos, 17.0);
                }
            }
        }
        if invaded {
            self.siege_origin.y = self.siege_start_y;
            if self.player.alive && !self.god {
                self.kill_player();
            }
        }
    }

    fn orbit_ai(&mut self, dt: f32) {
        let d = self.d();
        self.ring_rot += dt * 0.35;
        let pulse = 1.0 + (self.stage_t * 1.3).sin() * 0.06;
        self.slots_world = self
            .slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let dir = if i < 8 || i >= 20 { 1.0 } else { -1.0 };
                vec2(s.x * pulse, s.y + self.ring_rot * dir)
            })
            .collect();
        let settled = self.enemies.iter().all(|e| !matches!(e.st, St::Wait | St::Spiral));
        if self.phase == Phase::Active && self.player.alive {
            self.lunge_t -= dt;
            let lunging = self.enemies.iter().filter(|e| e.st == St::Lunge).count();
            if self.lunge_t <= 0.0 && lunging < 3 + (d / 3.0) as usize {
                self.lunge_t = (1.8 - d * 0.1).max(0.6) * gen_range(0.7, 1.3);
                let cands: Vec<usize> = (0..self.enemies.len()).filter(|&i| self.enemies[i].st == St::Ring).collect();
                if !cands.is_empty() {
                    let i = cands[gen_range(0, cands.len())];
                    let e = &mut self.enemies[i];
                    e.st = St::Lunge;
                    e.timer = 0.0;
                    e.shots = 1 + (d / 4.0) as i32;
                    e.fire_cd = 0.5;
                    self.sfx.play(&self.sfx.dive, 0.3);
                }
            }
            // ring stragglers fire outward
            if settled && gen_range(0.0, 1.0) < dt * (1.1 + d * 0.12) {
                let c: Vec<Vec2> = self.enemies.iter().filter(|e| e.st == St::Ring).map(|e| e.pos).collect();
                if !c.is_empty() {
                    let p = c[gen_range(0, c.len())];
                    self.enemy_fire(p, false);
                }
            }
        }
    }

    fn boss_ai(&mut self, dt: f32) {
        let d = self.d();
        let fmul = self.settings.fire_mul();
        let ppos = self.player.pos;
        let palive = self.player.alive;
        let mut fire: Vec<(Vec2, Vec2)> = vec![];
        let mut spawn: Vec<Vec2> = vec![];
        let mut died = false;
        if let Some(b) = self.boss.as_mut() {
            b.t += dt;
            b.flash = (b.flash - dt * 4.0).max(0.0);
            b.hint = (b.hint - dt).max(0.0);
            // trailing damage bar eases down to the real value
            b.shown += (b.hp.max(0) as f32 - b.shown) * (1.0 - (-dt * 2.5).exp());
            if b.dying > 0.0 {
                b.dying -= dt;
                if gen_range(0.0, 1.0) < dt * 14.0 {
                    let p = b.pos + vec2(gen_range(-70.0, 70.0), gen_range(-60.0, 60.0));
                    self.fx.explode(p, ORANGE, gen_range(0.7, 1.4));
                    self.sfx.play(&self.sfx.boom, 0.5);
                }
                b.pos.y += dt * 12.0;
                if b.dying <= 0.0 {
                    died = true;
                }
            } else if b.entering {
                b.pos.y += (215.0 - b.pos.y) * (1.0 - (-dt * 1.3).exp());
                if b.pos.y > 205.0 && self.phase == Phase::Active {
                    b.entering = false;
                    b.t = 0.0;
                    b.hint = 5.0;
                }
            } else {
                let goal = vec2(300.0 + (b.t * 0.45).sin() * 150.0, 220.0 + (b.t * 0.9).sin() * 28.0);
                b.pos = b.pos.lerp(goal, 1.0 - (-dt * 3.0).exp());
                let rage = b.hp * 2 < b.max_hp;
                b.burst_t -= dt;
                if b.burst_t <= 0.0 && palive {
                    b.burst_t = (if rage { 1.8 } else { 2.6 } - (d * 0.04).min(0.6)) / fmul;
                    let n = 14 + (d as usize / 3).min(8);
                    let off = gen_range(0.0, TAU);
                    for k in 0..n {
                        let a = off + k as f32 * TAU / n as f32;
                        fire.push((b.core(), vec2(a.cos(), a.sin()) * (150.0 + d * 4.0)));
                    }
                }
                if rage && palive {
                    b.spiral_t -= dt;
                    if b.spiral_t <= 0.0 {
                        b.spiral_t = 0.11;
                        b.spiral_a += 0.42;
                        for arm in 0..2 {
                            let a = b.spiral_a + arm as f32 * PI;
                            fire.push((b.core(), vec2(a.cos(), a.sin()) * 170.0));
                        }
                    }
                }
                b.pod_t -= dt;
                if b.pod_t <= 0.0 && palive {
                    b.pod_t = 1.3 - (d * 0.03).min(0.5);
                    for i in 0..2 {
                        if b.pods[i] > 0 {
                            let p = b.pod_pos(i) + vec2(0.0, 18.0);
                            for s in [-0.15, 0.0, 0.15] {
                                let v = aim(p, ppos, 260.0 + d * 8.0, 0.0);
                                let (sn, cs) = (s as f32).sin_cos();
                                fire.push((p, vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs)));
                            }
                        }
                    }
                }
                b.spawn_t -= dt;
                if b.spawn_t <= 0.0 {
                    b.spawn_t = 7.0;
                    spawn.push(b.pos + vec2(-60.0, 40.0));
                    spawn.push(b.pos + vec2(60.0, 40.0));
                }
            }
        }
        for (p, v) in fire {
            if self.eshots.len() < 70 {
                self.eshots.push(EShot { pos: p, vel: v, orbit: false, big: true });
            }
        }
        if !spawn.is_empty() {
            self.sfx.play(&self.sfx.eshoot, 0.4);
        }
        for p in spawn {
            let mut e = Enemy::new(Kind::Drone, 0);
            let tx = ppos.x;
            let s = if p.x < 300.0 { -1.0 } else { 1.0 };
            let ctrl = [p, p + v2(s * 80.0, 40.0), v2(tx + s * 60.0, 420.0), v2(tx, 560.0), v2(tx - s * 40.0, 700.0), v2(tx - s * 80.0, 820.0), v2(tx - s * 90.0, 880.0)];
            e.path = Some(Path::new(&ctrl));
            e.st = St::Dive;
            e.escort = true;
            e.pos = p;
            e.speed = 300.0;
            e.shots = 1;
            e.fire_cd = 0.5;
            self.enemies.push(e);
        }
        if died {
            let b = self.boss.take().unwrap();
            self.fx.explode(b.pos, MAGENTA, 4.0);
            self.fx.explode(b.pos + vec2(40.0, 20.0), ORANGE, 2.5);
            self.fx.explode(b.pos - vec2(40.0, 10.0), YELLOW, 2.5);
            self.fx.flash = 1.0;
            self.fx.shake = 18.0;
            self.sfx.play(&self.sfx.big_boom, 1.0);
            self.rumble.push((1.0, 1.0, 1200));
            let pts = 20000 + 5000 * ((self.stage - 1) / 7);
            self.add_score(pts, false);
            self.fx.popup(b.pos, format!("{pts}"), YELLOW);
            for e in &mut self.enemies {
                e.dead = true;
            }
            self.eshots.clear();
        }
    }

    fn move_enemies(&mut self, dt: f32) {
        let d = self.d();
        let slots = std::mem::take(&mut self.slots_world);
        let mode = self.mode;
        let spd = self.settings.speed_mul();
        let ppos = self.player.pos;
        let pang = self.player.ang;
        let palive = self.player.alive;
        let mut shots: Vec<Vec2> = vec![];
        let mut landed_siege = false;
        for e in &mut self.enemies {
            e.prev = e.pos;
            e.anim += dt;
            e.flash = (e.flash - dt * 6.0).max(0.0);
            match e.st {
                St::Wait => {
                    e.delay -= dt;
                    if e.delay <= 0.0 {
                        if mode == Mode::Orbit {
                            e.st = St::Spiral;
                            e.pos = polar(e.r, e.th);
                            e.prev = e.pos;
                        } else if let Some(p) = &e.path {
                            e.st = if e.escort { St::Fly } else { St::Enter };
                            e.pos = p.at(0.0);
                            e.prev = e.pos;
                        }
                    }
                }
                St::Enter | St::Dive | St::Fly => {
                    e.d += e.speed * spd * dt;
                    let p = e.path.as_ref().unwrap();
                    e.pos = p.at(e.d);
                    if e.st != St::Fly && e.shots > 0 {
                        e.fire_cd -= dt;
                        if e.fire_cd <= 0.0 && e.pos.y > 120.0 && e.pos.y < PY - 160.0 {
                            e.shots -= 1;
                            e.fire_cd = 0.32;
                            shots.push(e.pos);
                        }
                    }
                    if e.d >= p.len {
                        match e.st {
                            St::Enter => e.st = St::Home,
                            St::Dive if e.escort => e.dead = true,
                            St::Dive => {
                                if mode == Mode::Siege {
                                    e.pos = vec2(slots.get(e.slot).map(|s| s.x).unwrap_or(300.0), -40.0);
                                    e.st = St::Siege;
                                } else {
                                    e.pos = vec2(slots.get(e.slot).map(|s| s.x).unwrap_or(300.0), -40.0);
                                    e.st = St::Home;
                                }
                                e.prev = e.pos;
                            }
                            _ => e.dead = true, // flew off-screen: gone
                        }
                    }
                }
                St::Home => {
                    if mode == Mode::Orbit {
                        let s = slots[e.slot];
                        e.r += (s.x - e.r) * (1.0 - (-dt * 3.0).exp());
                        e.th += wrap(s.y - e.th) * (1.0 - (-dt * 3.0).exp());
                        e.pos = polar(e.r, e.th);
                        if (s.x - e.r).abs() < 3.0 && wrap(s.y - e.th).abs() < 0.03 {
                            e.st = St::Ring;
                        }
                    } else {
                        let target = slots[e.slot];
                        let to = target - e.pos;
                        let dist = to.length();
                        let sp = (300.0 + d * 8.0) * spd;
                        if dist < sp * dt + 1.0 {
                            e.pos = target;
                            e.st = St::Form;
                        } else {
                            e.pos += to / dist * sp * dt;
                        }
                    }
                }
                St::Form => {
                    e.pos = slots[e.slot];
                }
                St::Siege => {
                    if e.delay > 0.0 {
                        e.delay -= dt;
                    } else {
                        let target = slots[e.slot];
                        e.pos = e.pos.lerp(target, 1.0 - (-dt * 14.0).exp());
                        landed_siege = true;
                    }
                }
                St::Spiral => {
                    let target = slots[e.slot].x;
                    e.r += (60.0 + e.r * 0.9) * dt;
                    e.th += 1.9 * dt;
                    e.pos = polar(e.r, e.th);
                    if e.r >= target {
                        e.st = St::Home;
                    }
                }
                St::Ring => {
                    let s = slots[e.slot];
                    e.r += (s.x - e.r) * (1.0 - (-dt * 6.0).exp());
                    e.th += wrap(s.y - e.th) * (1.0 - (-dt * 6.0).exp());
                    e.pos = polar(e.r, e.th);
                }
                St::Lunge => {
                    e.timer += dt;
                    let out = e.timer < 1.5;
                    let tr = if out { ORBIT_R - 40.0 } else { slots[e.slot].x };
                    let tth = if out { pang } else { slots[e.slot].y };
                    let k = 1.0 - (-dt * if out { 1.8 } else { 2.5 }).exp();
                    e.r += (tr - e.r) * k;
                    e.th += wrap(tth - e.th) * k * 0.9;
                    e.pos = polar(e.r, e.th);
                    if out && e.shots > 0 {
                        e.fire_cd -= dt;
                        if e.fire_cd <= 0.0 && palive {
                            e.shots -= 1;
                            e.fire_cd = 0.35;
                            shots.push(e.pos);
                        }
                    }
                    if !out && (e.r - tr).abs() < 4.0 {
                        e.st = St::Ring;
                    }
                }
                St::Pulled => {}
                St::Drift => {
                    e.pos += e.vel * spd * dt;
                    if e.kind != Kind::Comet && (e.pos.x < 20.0 && e.vel.x < 0.0 && e.pos.y > 0.0 || e.pos.x > W - 20.0 && e.vel.x > 0.0 && e.mini) {
                        e.vel.x = -e.vel.x;
                    }
                    if e.shots > 0 {
                        e.fire_cd -= dt;
                        if e.fire_cd <= 0.0 && e.pos.y > 60.0 && e.pos.y < PY - 160.0 && e.pos.x > 0.0 && e.pos.x < W && palive {
                            e.shots -= 1;
                            e.fire_cd = 0.9;
                            shots.push(e.pos);
                        }
                    }
                    if e.pos.y > H + 60.0 || e.pos.y < -120.0 || e.pos.x < -260.0 || e.pos.x > W + 260.0 {
                        e.dead = true;
                    }
                }
                St::Cross => {
                    e.pos += e.vel * dt;
                    e.pos.y = 82.0 + (e.anim * 3.0).sin() * 6.0;
                    if e.pos.x < -80.0 || e.pos.x > W + 80.0 {
                        e.dead = true;
                    }
                }
            }
            // perspective scale + facing
            if mode == Mode::Orbit {
                let r = e.pos.distance(CEN);
                e.scale = (0.3 + 0.75 * (r / ORBIT_R)).clamp(0.3, 1.05);
                let out = (e.pos - CEN).normalize_or_zero();
                let target = art::angle_down(out);
                e.face += wrap(target - e.face) * (1.0 - (-dt * 10.0).exp());
            } else {
                if e.kind == Kind::Comet {
                    e.face += e.th * dt;
                    continue;
                }
                e.scale = if e.st == St::Siege { 0.8 } else if e.mini { 0.6 } else { 1.0 };
                let vel = (e.pos - e.prev) / dt.max(1e-4);
                let target = if matches!(e.st, St::Form | St::Siege | St::Cross | St::Wait) || vel.length() < 40.0 {
                    0.0
                } else {
                    art::angle_down(vel.normalize())
                };
                e.face += wrap(target - e.face) * (1.0 - (-dt * 12.0).exp());
            }
        }
        let _ = landed_siege;
        self.slots_world = slots;
        for p in shots {
            self.enemy_fire(p, false);
        }
        let _ = ppos;
    }

    // ───────────────────────── collisions & scoring ─────────────────────────

    fn add_score(&mut self, pts: u32, chain: bool) -> u32 {
        let mult = if chain { self.multiplier() } else { 1 };
        let p = pts * mult;
        self.score += p;
        if self.next_life > 0 && self.score >= self.next_life {
            self.lives += 1;
            self.next_life += settings::BONUS[self.settings.bonus].2;
            self.sfx.play(&self.sfx.life, 0.7);
            self.fx.popup(self.player.pos - vec2(0.0, 50.0), "1UP".into(), GREEN);
        }
        p
    }

    fn multiplier(&self) -> u32 {
        (1 + self.chain / 6).min(8)
    }

    fn kill_enemy(&mut self, i: usize) {
        let (pos, kind, carrier, diving, points) = {
            let e = &mut self.enemies[i];
            if e.dead {
                return;
            }
            e.dead = true;
            (e.pos, e.kind, e.carrier, e.diving(), e.points())
        };
        self.chain += 1;
        self.chain_t = 1.25;
        self.nova = (self.nova + 0.03 * (1.0 + self.chain as f32 * 0.08)).min(1.0);
        let tint = match kind {
            Kind::Drone if carrier => YELLOW,
            Kind::Drone => MAGENTA,
            Kind::Stinger => GREEN,
            Kind::Warden => VIOLET,
            Kind::Saucer => RED,
            Kind::Comet => Color::new(0.6, 0.85, 1.0, 1.0),
        };
        let (tier, split, evel) = (self.enemies[i].r as i32, self.enemies[i].split, self.enemies[i].vel);
        if kind == Kind::Comet && tier > 1 {
            let v = if evel == Vec2::ZERO { vec2(0.0, 90.0) } else { evel };
            for s in [-1.0f32, 1.0] {
                let (sn, cs) = (0.55 * s).sin_cos();
                let nv = vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs) * 1.2;
                self.spawn_comet(pos + vec2(s * 10.0, 0.0), nv, tier - 1);
            }
            self.fx.shards(pos, vec2(0.0, 1.0), 8);
        }
        if split {
            let d = self.d();
            for s in [-1.0f32, 1.0] {
                let mut e = Enemy::new(kind, 0);
                e.st = St::Drift;
                e.mini = true;
                e.pos = pos + vec2(s * 12.0, 0.0);
                e.prev = e.pos;
                e.vel = vec2(s * 110.0, 95.0 + d * 5.0);
                e.shots = 1;
                e.fire_cd = gen_range(0.3, 1.0);
                self.enemies.push(e);
            }
            self.fx.popup(pos, "SPLIT!".into(), MAGENTA);
        }
        let scale = match kind {
            Kind::Warden => 1.4,
            Kind::Saucer => 1.6,
            _ => 1.0,
        } * self.enemies[i].scale.max(0.6);
        self.fx.explode(pos, tint, scale);
        self.rumble.push((0.15 * scale, 0.35 * scale, 90));
        if self.mode == Mode::Gauntlet {
            self.g_hits += 1;
        }
        let base = if kind == Kind::Saucer { [300, 500, 800, 1500][gen_range(0, 4)] } else { points };
        let got = self.add_score(base, true);
        if diving || kind == Kind::Saucer || got >= 800 {
            self.fx.popup(pos, format!("{got}"), if kind == Kind::Saucer { RED } else { STEEL });
        }
        if kind == Kind::Saucer {
            self.sfx.stop(&self.sfx.ufo);
            self.sfx.play(&self.sfx.big_boom, 0.7);
            self.hitstop = 0.06;
        } else if kind == Kind::Warden {
            self.sfx.play(&self.sfx.big_boom, 0.45);
            self.hitstop = 0.03;
        } else {
            self.sfx.play(&self.sfx.boom, 0.45);
        }
        // drops
        let roll = gen_range(0.0, 1.0);
        let chance = if self.mode == Mode::Orbit { 0.02 } else { 0.012 } * self.settings.drop_mul();
        let random_drop = roll < chance && self.drops_left > 0;
        if random_drop {
            self.drops_left -= 1;
        }
        let saucer = kind == Kind::Saucer;
        if (carrier || random_drop || saucer) && self.mode != Mode::Gauntlet {
            let r = gen_range(0, 100);
            let kind = if saucer {
                if r < 50 { Pow::Freeze } else { Pow::Tractor }
            } else if r < 28 {
                Pow::Twin
            } else if r < 44 {
                Pow::Spread
            } else if r < 56 {
                Pow::Shield
            } else if r < 68 {
                Pow::Tractor
            } else if r < 78 {
                Pow::Freeze
            } else if r < 93 || self.stage < 2 || self.warp_pending || !self.settings.warp {
                Pow::Nova
            } else {
                Pow::Warp
            };
            let vel = if self.mode == Mode::Orbit {
                (pos - CEN).normalize_or_zero() * 90.0
            } else {
                vec2(0.0, 110.0)
            };
            self.caps.push(Cap { pos, vel, kind, t: 0.0 });
        }
    }

    fn kill_player(&mut self) {
        self.hits_taken += 1;
        if self.god {
            return;
        }
        let p = &mut self.player;
        if p.shield {
            p.shield = false;
            p.invuln = 1.2;
            self.fx.ring(p.pos, CYAN, 140.0, 0.4);
            self.fx.sparks(p.pos, 24, 380.0, CYAN);
            self.sfx.play(&self.sfx.hit, 0.8);
            self.rumble.push((0.5, 0.8, 220));
            return;
        }
        p.alive = false;
        p.respawn = 2.4;
        p.weapon = Weapon::Single;
        p.y = PY;
        p.vy = 0.0;
        let pos = p.pos;
        self.wings.clear();
        self.tractor_t = 0.0;
        self.lives -= 1;
        self.fx.explode(pos, CYAN, 2.4);
        self.fx.flash = 0.5;
        self.fx.shake = 12.0;
        self.sfx.play(&self.sfx.die, 0.9);
        self.rumble.push((1.0, 1.0, 600));
        self.chain = 0;
        self.eshots.clear();
        self.hitstop = 0.12;
        if self.lives < 0 {
            self.player.respawn = 2.0;
        }
    }

    fn collide(&mut self) {
        // player shots vs barriers
        let mut i = 0;
        while i < self.shots.len() {
            let p = self.shots[i].pos;
            let n: usize = self.barriers.iter_mut().map(|b| b.hit(p, 6.0)).sum();
            if n > 0 {
                self.fx.sparks(p, 6, 200.0, ORANGE);
                self.fx.shards(p, vec2(0.0, 1.0), (n / 25).clamp(3, 10));
                self.shots.swap_remove(i);
            } else {
                i += 1;
            }
        }
        // player shots vs enemies
        let mut si = 0;
        while si < self.shots.len() {
            let sp = self.shots[si].pos;
            let srad = if self.shots[si].orbit { 4.0 * (sp.distance(CEN) / ORBIT_R).max(0.4) } else { 5.0 };
            let mut hit = None;
            for (ei, e) in self.enemies.iter().enumerate() {
                if e.dead || e.st == St::Wait || (e.st == St::Siege && e.delay > 0.0) {
                    continue;
                }
                if e.pos.distance(sp) < e.radius() + srad {
                    hit = Some(ei);
                    break;
                }
            }
            if let Some(ei) = hit {
                self.shots.swap_remove(si);
                let e = &mut self.enemies[ei];
                e.hp -= 1;
                e.flash = 1.0;
                if e.hp <= 0 {
                    self.kill_enemy(ei);
                } else {
                    let p = e.pos;
                    self.fx.hit(p, ORANGE);
                    self.sfx.play(&self.sfx.hit, 0.45);
                }
                continue;
            }
            // boss
            if self.boss_hit(sp) {
                self.shots.swap_remove(si);
                continue;
            }
            si += 1;
        }

        // enemy shots vs barriers / player
        let pp = self.player.pos;
        let vulnerable = self.player.alive && self.player.invuln <= 0.0 && self.phase != Phase::Warp;
        let mut player_hit = false;
        let mut k = 0;
        while k < self.eshots.len() {
            let s = &self.eshots[k];
            let p = s.pos;
            let r = if s.big { 7.0 } else { 5.0 };
            let n: usize = self.barriers.iter_mut().map(|b| b.hit(p, 7.5)).sum();
            if n > 0 {
                self.fx.sparks(p, 6, 180.0, ORANGE);
                self.fx.shards(p, vec2(0.0, -1.0), (n / 25).clamp(3, 10));
                self.eshots.swap_remove(k);
                continue;
            }
            if vulnerable && p.distance(pp) < 9.0 + r {
                player_hit = true;
                self.eshots.swap_remove(k);
                continue;
            }
            if self.player.alive {
                let hitw = (0..self.wings.len()).find(|&w| wing_pos(self.mode, pp, self.player.ang, w).distance(p) < 14.0 + r);
                if let Some(w) = hitw {
                    let wp = wing_pos(self.mode, pp, self.player.ang, w);
                    self.wings.remove(w);
                    self.fx.explode(wp, ORANGE, 0.9);
                    self.sfx.play(&self.sfx.boom, 0.5);
                    self.eshots.swap_remove(k);
                    continue;
                }
            }
            k += 1;
        }
        // enemy bodies vs player
        if vulnerable {
            let mut ram = None;
            for (i, e) in self.enemies.iter().enumerate() {
                if !e.dead && e.st != St::Wait && e.pos.distance(pp) < e.radius() * 0.8 + 12.0 {
                    ram = Some(i);
                    break;
                }
            }
            if let Some(i) = ram {
                self.kill_enemy(i);
                player_hit = true;
            }
            if let Some(b) = &self.boss {
                if b.dying <= 0.0 && b.pos.distance(pp) < 70.0 {
                    player_hit = true;
                }
            }
        }
        if player_hit {
            self.kill_player();
        }
    }

    fn boss_hit(&mut self, sp: Vec2) -> bool {
        let Some(b) = self.boss.as_mut() else { return false };
        if b.dying > 0.0 || b.entering {
            return false;
        }
        for i in 0..2 {
            if b.pods[i] > 0 && b.pod_pos(i).distance(sp) < 22.0 {
                b.pods[i] -= 1;
                let p = b.pod_pos(i);
                if b.pods[i] == 0 {
                    self.fx.explode(p, ORANGE, 1.6);
                    self.sfx.play(&self.sfx.big_boom, 0.6);
                    let pts = self.add_score(2000, true);
                    self.fx.popup(p, format!("{pts}"), YELLOW);
                } else {
                    self.fx.hit(p, ORANGE);
                    self.sfx.play(&self.sfx.hit, 0.35);
                }
                return true;
            }
        }
        for i in 0..b.plates.len() {
            if b.plates[i] > 0 && b.plate_pos(i).distance(sp) < 17.0 {
                b.plates[i] -= 1;
                let p = b.plate_pos(i);
                if b.plates[i] == 0 {
                    self.fx.explode(p, STEEL, 0.8);
                    self.sfx.play(&self.sfx.boom, 0.4);
                    self.add_score(300, true);
                } else {
                    self.fx.hit(p, STEEL);
                    self.sfx.play(&self.sfx.hit, 0.3);
                }
                return true;
            }
        }
        if b.core().distance(sp) < 22.0 {
            b.deflects = 0;
            b.hint = b.hint.min(0.5);
            b.hp -= 1;
            b.flash = 1.0;
            let c = b.core();
            self.fx.hit(c, RED);
            self.sfx.play(&self.sfx.hit, 0.4);
            if b.hp <= 0 {
                b.dying = 2.2;
                self.eshots.clear();
                self.sfx.play(&self.sfx.die, 0.8);
            }
            return true;
        }
        // armoured shell deflects, except the open channel below the eye
        let q = (sp - b.pos) / vec2(48.0, 60.0);
        let in_channel = (sp.x - b.core().x).abs() < 22.0 && sp.y > b.core().y;
        if q.length() < 1.0 && !in_channel {
            b.deflects += 1;
            if b.deflects >= 14 {
                b.deflects = 0;
                b.hint = 3.0;
            }
            self.fx.sparks(sp, 3, 150.0, STEEL);
            return true;
        }
        false
    }

    fn update_caps(&mut self, dt: f32) {
        let pp = self.player.pos;
        let alive = self.player.alive;
        let mut got = vec![];
        for (i, c) in self.caps.iter_mut().enumerate() {
            c.t += dt;
            c.pos += c.vel * dt;
            if self.mode != Mode::Orbit {
                c.pos.x += (c.t * 3.0).sin() * 30.0 * dt;
            }
            if alive && c.pos.distance(pp) < 30.0 {
                got.push(i);
            }
        }
        for &i in got.iter().rev() {
            let c = self.caps.swap_remove(i);
            self.collect(c.kind, c.pos);
        }
        self.caps.retain(|c| c.pos.y < H + 30.0 && c.pos.distance(CEN) < 620.0);
    }

    fn collect(&mut self, k: Pow, pos: Vec2) {
        self.sfx.play(&self.sfx.power, 0.6);
        self.rumble.push((0.0, 0.4, 120));
        self.fx.ring(pos, k.color(), 120.0, 0.35);
        let label = match k {
            Pow::Twin => {
                if self.player.weapon == Weapon::Single {
                    self.player.weapon = Weapon::Twin;
                }
                self.player.weapon_t = 18.0;
                "TWIN SHOT"
            }
            Pow::Spread => {
                // WIDE needs TWIN first
                let w = if self.player.weapon == Weapon::Single { Weapon::Twin } else { Weapon::Spread };
                self.player.weapon = w;
                self.player.weapon_t = 18.0;
                if w == Weapon::Twin { "TWIN SHOT" } else { "WIDE SHOT" }
            }
            Pow::Shield => {
                self.player.shield = true;
                "SHIELD"
            }
            Pow::Nova => {
                self.nova = 1.0;
                "NOVA READY"
            }
            Pow::Tractor => {
                if self.wings.len() >= 3 {
                    self.add_score(2000, false);
                    "WINGS FULL 2000"
                } else {
                    self.tractor_t = 4.5;
                    "TRACTOR BEAM"
                }
            }
            Pow::Freeze => {
                self.freeze_t = 4.0;
                "TIME FREEZE"
            }
            Pow::Warp => {
                self.warp_pending = true;
                "HYPERWARP!"
            }
        };
        self.add_score(500, false);
        self.fx.popup(pos - vec2(0.0, 20.0), label.into(), k.color());
    }

    fn update_nova(&mut self, dt: f32) {
        let Some((c, r)) = self.nova_wave else { return };
        let nr = r + 900.0 * dt;
        self.nova_wave = if nr > 1100.0 { None } else { Some((c, nr)) };
        let mut kills = vec![];
        for (i, e) in self.enemies.iter_mut().enumerate() {
            if !e.dead && !e.nova_hit && e.st != St::Wait && e.pos.distance(c) < nr {
                e.nova_hit = true;
                kills.push(i);
            }
        }
        for i in kills {
            self.enemies[i].hp = 0;
            self.kill_enemy(i);
        }
        self.eshots.retain(|s| s.pos.distance(c) > nr);
        if let Some(b) = self.boss.as_mut() {
            if b.dying <= 0.0 && !b.entering && b.core().distance(c) < nr && b.core().distance(c) > r {
                b.hp -= 15;
                b.flash = 1.0;
                for p in b.plates.iter_mut() {
                    *p = 0;
                }
                if b.hp <= 0 {
                    b.hp = 0;
                    b.dying = 2.2;
                }
            }
        }
    }
}

fn v2(x: f32, y: f32) -> Vec2 {
    vec2(x, y)
}

// ───────────────────────── drawing ─────────────────────────

impl Game {
    pub fn draw(&self) {
        clear_background(Color::new(0.006, 0.0, 0.024, 1.0));
        self.draw_background();
        if self.scene == Scene::Operator {
            self.draw_operator();
            return;
        }
        if self.scene == Scene::Attract {
            self.draw_attract();
            self.draw_hold();
            return;
        }
        self.draw_world();
        self.draw_hud();
        self.draw_overlay();
    }

    fn additive<F: FnOnce()>(&self, f: F) {
        gl_use_material(&self.art.additive);
        f();
        gl_use_default_material();
    }

    fn draw_background(&self) {
        let a = &self.art;
        let orbit = self.scene == Scene::Play && self.mode == Mode::Orbit;
        let boss = self.scene == Scene::Play && self.mode == Mode::Boss;
        if orbit {
            spr(&a.nebula, CEN, 1250.0, self.t * 0.03, Color::new(0.9, 0.8, 1.0, 0.9));
            spr(&a.nebula, CEN, 900.0, -self.t * 0.05 + 1.0, Color::new(0.5, 0.9, 1.0, 0.5));
            self.additive(|| {
                for i in 0..10 {
                    let k = (self.t * 0.22 + i as f32 / 10.0).fract();
                    let r = 18.0 * (k * 3.6).exp();
                    spr(&a.ring, CEN, r * 2.0, 0.0, Color::new(0.5, 0.3, 1.0, k * (1.0 - k) * 0.35));
                }
                spr(&a.glow, CEN, 260.0, 0.0, Color::new(0.5, 0.3, 1.0, 0.25));
            });
            spr(&a.planet, CEN, 120.0, self.t * 0.05, WHITE);
        } else {
            let tint = if boss { Color::new(1.0, 0.55, 0.6, 0.95) } else { Color::new(1.0, 1.0, 1.0, 0.95) };
            let h = 1200.0;
            let off = (self.scroll * 0.22) % h;
            for k in 0..2 {
                draw_texture_ex(&a.nebula, 0.0, off - h * k as f32, tint, DrawTextureParams { dest_size: Some(vec2(W, h)), ..Default::default() });
            }
            let off2 = (self.scroll * 0.4 + 300.0) % h;
            for k in 0..2 {
                draw_texture_ex(
                    &a.nebula,
                    0.0,
                    off2 - h * k as f32,
                    Color::new(0.4, 0.9, 1.0, 0.35),
                    DrawTextureParams { dest_size: Some(vec2(W, h)), flip_x: true, ..Default::default() },
                );
            }
            // distant planet + moon drift slowly with parallax
            let py = 230.0 + ((self.scroll * 0.03) % 1400.0);
            let py = if py > 1000.0 { py - 1400.0 } else { py };
            let ptint = if boss { Color::new(1.0, 0.6, 0.6, 1.0) } else { WHITE };
            spr(&a.planet, vec2(480.0, py), 250.0, 0.0, Color::new(ptint.r * 0.8, ptint.g * 0.8, ptint.b * 0.8, 1.0));
            let my = 520.0 + ((self.scroll * 0.06) % 1600.0);
            let my = if my > 1000.0 { my - 1600.0 } else { my };
            spr(&a.moon, vec2(110.0, my), 64.0, 0.0, WHITE);
        }
        // stars
        self.additive(|| {
            for s in &self.stars {
                let tw = 0.6 + 0.4 * (self.t * 3.0 + s.tw).sin();
                let c = Color::new(0.75 + s.z * 0.25, 0.85, 1.0, (0.35 + s.z * 0.65) * tw);
                if orbit {
                    let r = s.p.distance(CEN);
                    let k = (r / 400.0).min(1.5);
                    let dir = (s.p - CEN).normalize_or_zero();
                    spr_wh(&a.spark, s.p, vec2(2.0 + k * 3.0 * s.z, 4.0 + k * 22.0 * s.z), art::angle_up(dir), c);
                } else if self.warp_speed > 0.05 {
                    let len = 4.0 + self.warp_speed * 90.0 * s.z;
                    spr_wh(&a.spark, s.p, vec2(2.0 + s.z * 2.0, len), 0.0, c);
                } else {
                    let sz = 2.0 + s.z * 5.0;
                    spr(&a.glow, s.p, sz, 0.0, c);
                    if s.z > 0.93 {
                        spr(&a.flare, s.p, 18.0 * tw, 0.0, with_a(c, 0.4 * tw));
                    }
                }
            }
        });
    }

    fn enemy_tex(&self, e: &Enemy) -> (&Texture2D, f32) {
        let a = &self.art;
        let frame = if e.st == St::Siege {
            (self.siege_step_i % 2) * 2 + 1
        } else {
            ((e.anim * 9.0) as usize) % 4
        };
        match e.kind {
            Kind::Drone if e.carrier => (&a.carrier[frame], 58.0),
            Kind::Drone => (&a.drone[frame], 58.0),
            Kind::Stinger => (&a.stinger[frame], 58.0),
            Kind::Warden if e.hp <= 1 => (&a.warden_dmg[frame], 66.0),
            Kind::Warden => (&a.warden[frame], 66.0),
            Kind::Saucer => (&a.saucer, 100.0),
            Kind::Comet => (&a.comet, 104.0),
        }
    }

    fn draw_world(&self) {
        let a = &self.art;
        // barriers
        // bastions: shadow, then the live carved texture
        for b in &self.barriers {
            draw_texture_ex(&b.tex, b.origin.x + 4.0, b.origin.y + 7.0, Color::new(0.0, 0.0, 0.0, 0.4), DrawTextureParams { dest_size: Some(vec2(BW, BH)), ..Default::default() });
            draw_texture_ex(&b.tex, b.origin.x, b.origin.y, WHITE, DrawTextureParams { dest_size: Some(vec2(BW, BH)), ..Default::default() });
        }
        if self.mode == Mode::Comet {
            // the colony world on the horizon
            let dmg = (self.colony / 100.0).clamp(0.0, 1.0);
            spr(&a.planet, vec2(300.0, H + 540.0), 1500.0, 0.0, Color::new(0.55 + 0.4 * dmg, 0.6 - 0.2 * dmg, 0.75 - 0.3 * dmg, 1.0));
        }
        self.fx.draw_smoke(a);
        self.fx.draw_shards();

        // shadows
        for e in &self.enemies {
            if e.st == St::Wait {
                continue;
            }
            let (t, sz) = self.enemy_tex(e);
            spr(t, e.pos + vec2(6.0, 10.0) * e.scale, sz * e.scale, e.face, Color::new(0.0, 0.0, 0.0, 0.35));
        }
        if let Some(b) = &self.boss {
            spr(&a.queen, b.pos + vec2(14.0, 22.0), 200.0, 0.0, Color::new(0.0, 0.0, 0.0, 0.35));
        }

        // boss
        if let Some(b) = &self.boss {
            let shake = if b.dying > 0.0 { vec2(gen_range(-3.0, 3.0), gen_range(-3.0, 3.0)) } else { Vec2::ZERO };
            for i in 0..2 {
                if b.pods[i] > 0 {
                    spr(&a.pod, b.pod_pos(i) + shake, 56.0, 0.0, WHITE);
                }
            }
            spr(&a.queen, b.pos + shake, 200.0, 0.0, WHITE);
            for i in 0..b.plates.len() {
                if b.plates[i] > 0 {
                    let dmg = 1.0 - 0.15 * (3 - b.plates[i].min(3)) as f32;
                    spr(&a.plate, b.plate_pos(i) + shake, 40.0, b.plate_ang(i), Color::new(dmg, dmg, dmg, 1.0));
                }
            }
        }

        // enemies
        for e in &self.enemies {
            if e.st == St::Wait {
                continue;
            }
            let (t, sz) = self.enemy_tex(e);
            spr(t, e.pos, sz * e.scale, e.face, WHITE);
        }

        // player
        let p = &self.player;
        let blink = p.invuln > 0.0 && (self.t * 20.0).sin() < 0.0;
        let pang = if self.mode == Mode::Orbit { art::angle_up((CEN - p.pos).normalize_or_zero()) } else { 0.0 };
        if p.alive && !blink && self.scene != Scene::GameOver {
            let tex = if (self.t * 30.0).sin() > 0.0 { &a.player } else { &a.player_hot };
            let w = 62.0 * (1.0 - p.bank.abs() * 0.5);
            spr_wh(tex, p.pos + vec2(8.0, 12.0), vec2(w, 62.0), pang, Color::new(0.0, 0.0, 0.0, 0.35));
            spr_wh(tex, p.pos, vec2(w, 62.0), pang, WHITE);
        }

        // captured wingmen
        if p.alive && !blink && self.scene != Scene::GameOver {
            for (i, &k) in self.wings.iter().enumerate() {
                let wp = wing_pos(self.mode, p.pos, p.ang, i);
                let fwd = if self.mode == Mode::Orbit { (CEN - wp).normalize_or_zero() } else { vec2(0.0, -1.0) };
                let frame = ((self.t * 9.0) as usize + i) % 4;
                let t = match k {
                    Kind::Warden => &a.warden[frame],
                    Kind::Stinger => &a.stinger[frame],
                    _ => &a.drone[frame],
                };
                spr(t, wp + vec2(6.0, 10.0), 46.0, art::angle_down(fwd), Color::new(0.0, 0.0, 0.0, 0.35));
                spr(t, wp, 46.0, art::angle_down(fwd), Color::new(0.85, 1.0, 1.0, 1.0));
            }
        }

        // capsules (body)
        for c in &self.caps {
            let bob = 1.0 + (c.t * 6.0).sin() * 0.06;
            spr(&a.orb, c.pos, 30.0 * bob, 0.0, c.kind.color());
        }

        // ── additive light pass ──
        self.additive(|| {
            // soft energy sheen sweeping across the bastions
            for b in &self.barriers {
                let sweep = ((self.t * 0.35 + b.origin.x * 0.003).fract() * 1.6 - 0.3) * BW;
                spr_wh(&a.glow, b.origin + vec2(sweep, BH * 0.3), vec2(26.0, 40.0), 0.3, Color::new(0.3, 0.8, 1.0, 0.12));
            }
            // enemy hit flashes and eye glows
            for e in &self.enemies {
                if e.st == St::Wait {
                    continue;
                }
                let (t, sz) = self.enemy_tex(e);
                if e.flash > 0.0 {
                    spr(t, e.pos, sz * e.scale, e.face, Color::new(1.0, 1.0, 1.0, e.flash));
                }
                if e.kind == Kind::Comet {
                    let back = -e.vel.normalize_or_zero();
                    let sc = e.scale;
                    for k in 1..7 {
                        let f = k as f32 / 7.0;
                        spr(&a.glow, e.pos + back * (14.0 + 26.0 * k as f32) * sc, (90.0 - 50.0 * f) * sc, 0.0, Color::new(0.35, 0.7, 1.0, 0.32 * (1.0 - f)));
                    }
                    spr(&a.glow, e.pos, 120.0 * sc, 0.0, Color::new(0.5, 0.8, 1.0, 0.25));
                }
                if e.split {
                    let pulse = 0.5 + 0.5 * (self.t * 8.0 + e.pos.x).sin();
                    spr(&a.glow, e.pos, 52.0 * e.scale, 0.0, Color::new(1.0, 0.2, 0.9, 0.2 + 0.3 * pulse));
                }
                if self.freeze_t > 0.0 {
                    spr(t, e.pos, sz * e.scale, e.face, Color::new(0.4, 0.8, 1.0, 0.45));
                }
                if e.st == St::Pulled {
                    spr(&a.glow, e.pos, 60.0, 0.0, Color::new(1.0, 0.6, 0.2, 0.5));
                }
                if e.carrier {
                    let pulse = 0.5 + 0.5 * (self.t * 6.0).sin();
                    spr(&a.glow, e.pos, 70.0 * e.scale, 0.0, Color::new(1.0, 0.7, 0.2, 0.25 + 0.25 * pulse));
                }
                if e.diving() {
                    let back = (e.prev - e.pos).normalize_or_zero();
                    spr(&a.glow, e.pos + back * 10.0, 34.0 * e.scale, 0.0, Color::new(1.0, 0.3, 0.7, 0.35));
                }
            }
            if let Some(b) = &self.boss {
                if b.hint > 0.0 && b.dying <= 0.0 {
                    let k = (b.hint * 2.0).min(1.0);
                    let r = 70.0 + (self.t * 6.0).sin().abs() * 18.0;
                    spr(&a.ring, b.core(), r, 0.0, Color::new(1.0, 0.9, 0.3, 0.9 * k));
                    spr(&a.ring, b.core(), r * 0.62, 0.0, Color::new(1.0, 0.4, 0.2, 0.7 * k));
                }
                let pulse = 0.6 + 0.4 * (self.t * 5.0).sin();
                spr(&a.glow, b.core(), 120.0, 0.0, Color::new(1.0, 0.2, 0.15, 0.35 * pulse + b.flash * 0.5));
                if b.flash > 0.0 {
                    spr(&a.queen, b.pos, 200.0, 0.0, Color::new(1.0, 0.6, 0.6, b.flash * 0.5));
                }
            }
            // tractor beam
            if p.alive && self.tractor_t > 0.0 {
                let fwd = if self.mode == Mode::Orbit { (CEN - p.pos).normalize_or_zero() } else { vec2(0.0, -1.0) };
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
            // wingmen engines
            if p.alive && !blink {
                for i in 0..self.wings.len() {
                    let wp = wing_pos(self.mode, p.pos, p.ang, i);
                    spr(&a.glow, wp, 40.0, 0.0, Color::new(0.3, 0.9, 1.0, 0.3));
                }
            }
            // player engine + shield
            if p.alive && !blink && self.scene != Scene::GameOver {
                let fwd = if self.mode == Mode::Orbit { (CEN - p.pos).normalize_or_zero() } else { vec2(0.0, -1.0) };
                let side = vec2(-fwd.y, fwd.x);
                let fl = 0.8 + 0.2 * (self.t * 47.0).sin();
                for s in [-1.0, 1.0] {
                    let noz = p.pos - fwd * 22.0 + side * s * 4.8;
                    spr(&a.glow, noz, 22.0 * fl, 0.0, Color::new(0.3, 0.8, 1.0, 0.9));
                    spr_wh(&a.spark, noz - fwd * 12.0 * fl, vec2(7.0, 26.0 * fl), pang, Color::new(0.4, 0.7, 1.0, 0.8));
                    spr_wh(&a.spark, noz - fwd * 6.0, vec2(3.5, 12.0 * fl), pang, Color::new(1.0, 1.0, 1.0, 0.9));
                }
                if p.shield {
                    let pulse = 0.75 + 0.25 * (self.t * 4.0).sin();
                    spr(&a.glow, p.pos, 110.0, 0.0, Color::new(0.2, 0.5, 1.0, 0.16));
                    spr(&a.shield, p.pos, 84.0, self.t * 0.4, Color::new(0.35, 0.75, 1.0, 0.75 * pulse));
                    spr(&a.shield, p.pos, 80.0, -self.t * 0.25 + 1.0, Color::new(0.6, 0.4, 1.0, 0.35));
                }
            }
            // player shots
            for s in &self.shots {
                let k = if s.orbit { (s.pos.distance(CEN) / ORBIT_R).clamp(0.35, 1.0) } else { 1.0 };
                let ang = art::angle_up(s.vel.normalize_or_zero());
                spr(&a.glow, s.pos, 26.0 * k, 0.0, Color::new(0.2, 0.6, 1.0, 0.35));
                spr_wh(&a.bolt, s.pos, vec2(9.0 * k, 34.0 * k), ang, Color::new(0.7, 0.95, 1.0, 1.0));
            }
            // enemy shots
            for s in &self.eshots {
                let k = if s.orbit { (s.pos.distance(CEN) / ORBIT_R).clamp(0.4, 1.2) } else { 1.0 };
                let (c, sz) = if s.big { (Color::new(1.0, 0.35, 0.55, 1.0), 20.0) } else { (Color::new(1.0, 0.45, 0.85, 1.0), 14.0) };
                spr(&a.glow, s.pos, sz * 2.4 * k, 0.0, with_a(c, 0.45));
                spr(&a.plasma, s.pos, sz * k, self.t * 8.0, c);
            }
            // capsule halos
            for c in &self.caps {
                spr(&a.glow, c.pos, 70.0, 0.0, with_a(c.kind.color(), 0.4));
                spr(&a.flare, c.pos + vec2(-5.0, -6.0), 26.0, 0.0, Color::new(1.0, 1.0, 1.0, 0.6));
            }
            // nova wave
            if let Some((c, r)) = self.nova_wave {
                let k = (1.0 - r / 1100.0).max(0.0);
                spr(&a.ring, c, r * 2.0, 0.0, Color::new(1.0, 0.9, 0.5, k));
                spr(&a.ring, c, r * 1.9, 0.0, Color::new(1.0, 0.4, 0.9, k * 0.7));
            }
            self.fx.draw_glow(a);
        });

        for c in &self.caps {
            font::center(c.kind.letter(), c.pos.x + 0.5, c.pos.y - 7.0, 2.0, Color::new(0.05, 0.05, 0.1, 0.95));
        }
        self.fx.draw_text();

        if self.fx.flash > 0.0 {
            draw_rectangle(0.0, 0.0, W, H, Color::new(1.0, 0.95, 0.9, self.fx.flash * 0.45));
        }
    }

    fn draw_hud(&self) {
        let red = Color::new(1.0, 0.3, 0.35, 1.0);
        let one_up = (self.t * 3.0).sin() > -0.3;
        if one_up {
            font::text("1UP", 22.0, 12.0, 2.4, red);
        }
        font::text(&format!("{:>7}", self.score), 14.0, 34.0, 3.0, WHITE);
        font::center("HI-SCORE", 300.0, 12.0, 2.4, red);
        font::center(&format!("{}", self.scores.best().max(self.score)), 300.0, 34.0, 3.0, WHITE);
        font::right("STAGE", W - 22.0, 12.0, 2.4, red);
        font::right(&format!("{:02}", self.stage), W - 22.0, 34.0, 3.0, WHITE);
        if self.settings.coin_mode {
            font::right(&format!("CREDIT {}", self.credits), W - 22.0, 62.0, 1.5, Color::new(0.6, 0.6, 0.8, 1.0));
        }

        // boss health
        if let Some(b) = &self.boss {
            if !b.entering || b.pos.y > 0.0 {
                let (x, y, w, h) = (150.0, 72.0, W - 230.0, 10.0);
                let frac = (b.hp.max(0) as f32 / b.max_hp as f32).clamp(0.0, 1.0);
                let shown = (b.shown / b.max_hp as f32).clamp(0.0, 1.0);
                font::right("QUEEN", x - 10.0, y - 1.0, 2.0, Color::new(1.0, 0.45, 0.6, 1.0));
                draw_rectangle(x - 3.0, y - 3.0, w + 6.0, h + 6.0, Color::new(0.05, 0.02, 0.08, 0.85));
                draw_rectangle_lines(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 1.5, Color::new(0.8, 0.3, 0.55, 0.9));
                draw_rectangle(x, y, w * shown, h, Color::new(1.0, 0.95, 0.9, 0.85));
                let segs = 40;
                for i in 0..segs {
                    let f = i as f32 / segs as f32;
                    if f >= frac {
                        break;
                    }
                    let rage = frac < 0.5;
                    let c = if rage {
                        Color::new(1.0, 0.25 + 0.2 * (self.t * 10.0).sin().abs(), 0.15, 1.0)
                    } else {
                        Color::new(1.0 - f * 0.3, 0.2 + f * 0.25, 0.55 + f * 0.4, 1.0)
                    };
                    draw_rectangle(x + f * w, y, w / segs as f32 - 1.5, h, c);
                }
                let plates = b.plates.iter().filter(|&&p| p > 0).count();
                font::text(&format!("{plates}"), x + w + 10.0, y - 1.0, 2.0, Color::new(0.7, 0.8, 1.0, 1.0));
                let _ = plates;
            }
            if b.hint > 0.0 && b.dying <= 0.0 && (self.t * 4.0).sin() > -0.4 {
                let k = (b.hint * 2.0).min(1.0);
                font::center("TARGET THE CORE!", 300.0, 330.0, 3.2, Color::new(1.0, 0.9, 0.3, k));
                font::center("BREAK THE ARMOUR RING - SHOOT THE RED EYE", 300.0, 368.0, 1.7, Color::new(1.0, 0.6, 0.4, k));
            }
        }

        // colony integrity (comet stage)
        if self.mode == Mode::Comet && self.scene == Scene::Play {
            let (x, y, w, h) = (150.0, 72.0, W - 230.0, 10.0);
            let dmg = (self.colony / 100.0).clamp(0.0, 1.0);
            let hp = 1.0 - dmg;
            let c = if hp > 0.6 { GREEN } else if hp > 0.3 { YELLOW } else { RED };
            let flash = hp > 0.3 || (self.t * 8.0).sin() > 0.0;
            font::right("COLONY", x - 10.0, y - 1.0, 2.0, c);
            draw_rectangle(x - 2.0, y - 2.0, w + 4.0, h + 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
            let segs = 30;
            let sw = w / segs as f32;
            for i in 0..segs {
                let f = (i as f32 + 0.5) / segs as f32;
                if f < hp && flash {
                    draw_rectangle(x + i as f32 * sw + 0.5, y, sw - 1.0, h, c);
                } else {
                    draw_rectangle(x + i as f32 * sw + 0.5, y, sw - 1.0, h, Color::new(0.15, 0.15, 0.22, 1.0));
                }
            }
            font::text(&format!("{}", self.comets_left), x + w + 10.0, y - 1.0, 2.0, Color::new(0.6, 0.85, 1.0, 1.0));
        }
        if self.freeze_t > 0.0 && (self.freeze_t > 1.0 || (self.t * 10.0).sin() > 0.0) {
            font::center("TIME FREEZE", 300.0, 100.0, 2.4, Color::new(0.75, 0.95, 1.0, 1.0));
        }
        // lives
        for i in 0..self.lives.clamp(0, 7) {
            spr(&self.art.player, vec2(28.0 + i as f32 * 26.0, H - 22.0), 30.0, 0.0, WHITE);
        }
        // weapon / shield tags
        let mut x = 28.0 + self.lives.clamp(0, 7) as f32 * 26.0 + 8.0;
        let wtag = match self.player.weapon {
            Weapon::Single => None,
            Weapon::Twin => Some(("TWIN", CYAN)),
            Weapon::Spread => Some(("WIDE", GREEN)),
        };
        if let Some((t, c)) = wtag {
            font::text(t, x, H - 28.0, 1.8, c);
            let tw = font::width(t, 1.8);
            let k = (self.player.weapon_t / 18.0).clamp(0.0, 1.0);
            let blink = k > 0.2 || (self.t * 8.0).sin() > 0.0;
            draw_rectangle(x, H - 13.0, tw, 3.0, Color::new(0.15, 0.15, 0.25, 1.0));
            if blink {
                draw_rectangle(x, H - 13.0, tw * k, 3.0, c);
            }
            x += tw + 10.0;
        }
        if self.player.shield {
            font::text("SHLD", x, H - 28.0, 1.8, Color::new(0.4, 0.6, 1.0, 1.0));
            x += font::width("SHLD", 1.8) + 10.0;
        }
        if !self.wings.is_empty() {
            let t = format!("WING{}", self.wings.len());
            font::text(&t, x, H - 28.0, 1.8, ORANGE);
        }
        if self.warp_pending {
            font::text("WARP", x + 50.0, H - 28.0, 1.8, MAGENTA);
        }

        // nova meter
        let (bx, by, bw, bh) = (W / 2.0 - 90.0, H - 18.0, 180.0, 7.0);
        draw_rectangle(bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, Color::new(0.1, 0.1, 0.16, 0.9));
        let steps = 30;
        for i in 0..steps {
            let f = i as f32 / steps as f32;
            if f < self.nova {
                let c = Color::new(1.0 - f * 0.6, 0.3 + f * 0.6, 0.8 + f * 0.2, 1.0);
                draw_rectangle(bx + f * bw, by, bw / steps as f32 - 1.0, bh, c);
            }
        }
        let ready = self.nova >= 1.0;
        let label = if ready { "NOVA READY [X]" } else { "NOVA" };
        if !ready || (self.t * 5.0).sin() > -0.2 {
            font::center(label, W / 2.0, by - 13.0, 1.6, if ready { YELLOW } else { Color::new(0.6, 0.6, 0.75, 1.0) });
        }
        // multiplier
        let m = self.multiplier();
        if m > 1 {
            let pulse = 1.0 + (self.chain_t * 8.0).sin().abs() * 0.1;
            font::right(&format!("x{m}"), W - 20.0, H - 36.0, 3.2 * pulse, YELLOW);
            font::right(&format!("CHAIN {}", self.chain), W - 20.0, H - 13.0, 1.5, ORANGE);
        }
    }

    fn draw_overlay(&self) {
        let blink = (self.t * 4.0).sin() > -0.4;
        if self.scene == Scene::Play {
            match self.phase {
                Phase::Intro => {
                    let k = (self.phase_t * 3.0).min(1.0);
                    let c = Color::new(1.0, 1.0, 1.0, k);
                    font::center(&format!("STAGE {:02}", self.stage), 300.0, 320.0, 5.0, c);
                    let mc = if self.mode == Mode::Boss { with_a(RED, if blink { 1.0 } else { 0.3 }) } else { with_a(CYAN, k) };
                    font::center(mode_name(self.mode), 300.0, 372.0, 3.0, mc);
                    if self.stage == 1 && self.phase_t < 2.4 {
                        font::center("PLAYER 1  READY", 300.0, 420.0, 2.2, with_a(YELLOW, k));
                    }
                }
                Phase::Clear => {
                    if self.mode == Mode::Gauntlet {
                        font::center("BONUS GAUNTLET", 300.0, 300.0, 3.2, CYAN);
                        font::center(&format!("TARGETS HIT  {} / {}", self.g_hits, self.g_total), 300.0, 350.0, 2.6, WHITE);
                        let t = if self.g_hits == self.g_total { "PERFECT!  10000".to_string() } else { format!("BONUS  {}", self.bonus) };
                        font::center(&t, 300.0, 390.0, 3.0, if blink { YELLOW } else { ORANGE });
                    } else if self.mode == Mode::Boss {
                        font::center("HIVE QUEEN DESTROYED", 300.0, 330.0, 3.2, YELLOW);
                    } else {
                        font::center("STAGE CLEAR", 300.0, 340.0, 4.0, GREEN);
                    }
                    if self.warp_pending {
                        font::center("HYPERWARP ENGAGED", 300.0, 440.0, 2.4, with_a(MAGENTA, if blink { 1.0 } else { 0.4 }));
                    }
                }
                Phase::Warp => {
                    font::center("HYPERWARP", 300.0, 330.0, 5.0, with_a(MAGENTA, if blink { 1.0 } else { 0.5 }));
                    font::center("SKIP 2 STAGES   +5000", 300.0, 390.0, 2.4, CYAN);
                }
                Phase::Active => {}
            }
            if self.paused {
                draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.0, 0.05, 0.55));
                font::center("PAUSED", 300.0, 370.0, 5.0, WHITE);
                font::center("P / START TO RESUME", 300.0, 420.0, 2.0, CYAN);
                font::center("ESC TO QUIT", 300.0, 450.0, 1.6, Color::new(0.6, 0.6, 0.8, 1.0));
            }
        }
        if self.scene == Scene::GameOver {
            font::center("GAME OVER", 300.0, 360.0, 6.0, RED);
        }
        self.draw_hold();
        if self.scene == Scene::Continue {
            draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.0, 0.05, 0.45));
            font::center("CONTINUE?", 300.0, 300.0, 5.0, CYAN);
            let n = self.continue_t.ceil().max(0.0) as i32;
            font::center(&format!("{n}"), 300.0, 360.0, 10.0, if blink { YELLOW } else { ORANGE });
            let msg = if self.settings.coin_mode && self.credits == 0 { "INSERT COIN" } else { "PRESS START" };
            font::center(msg, 300.0, 460.0, 2.6, WHITE);
        }
        if self.scene == Scene::Initials {
            draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.0, 0.05, 0.6));
            font::center("NEW HIGH SCORE!", 300.0, 250.0, 4.0, YELLOW);
            font::center(&format!("{}", self.score), 300.0, 300.0, 3.5, WHITE);
            font::center("ENTER YOUR INITIALS", 300.0, 360.0, 2.4, CYAN);
            for i in 0..3 {
                let x = 300.0 + (i as f32 - 1.0) * 60.0;
                let c = if i == self.ini_pos && blink { YELLOW } else { WHITE };
                font::center(&(self.initials[i] as char).to_string(), x, 410.0, 7.0, c);
                if i == self.ini_pos {
                    draw_rectangle(x - 18.0, 465.0, 36.0, 4.0, YELLOW);
                }
            }
            font::center("UP/DOWN  CHANGE    FIRE  NEXT    B  BACK", 300.0, 510.0, 1.8, Color::new(0.7, 0.7, 0.85, 1.0));
        }
    }

    fn draw_hold(&self) {
        if self.service_t > 0.0 && self.scene != Scene::Operator {
            let k = (self.service_t / 3.0).min(1.0);
            draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.0, 0.05, 0.5));
            font::center("OPERATOR SETUP", 300.0, 350.0, 3.0, YELLOW);
            draw_rectangle(170.0, 395.0, 260.0, 12.0, Color::new(0.15, 0.15, 0.25, 1.0));
            draw_rectangle(170.0, 395.0, 260.0 * k, 12.0, CYAN);
            font::center("KEEP HOLDING", 300.0, 420.0, 1.8, Color::new(0.7, 0.7, 0.85, 1.0));
        }
    }

    fn draw_attract(&self) {
        let a = &self.art;
        let blink = (self.t * 3.0).sin() > -0.3;
        // logo
        let lx = 300.0;
        let glow_c = Color::new(1.0, 0.25, 0.7, 0.9);
        self.additive(|| {
            spr(&a.glow, vec2(lx, 120.0), 600.0, 0.0, Color::new(0.8, 0.2, 0.8, 0.25));
        });
        font::center("STARHIVE", lx + 3.0, 92.0, 10.0, Color::new(0.2, 0.05, 0.4, 1.0));
        font::center("STARHIVE", lx, 88.0, 10.0, glow_c);
        let sheen = (self.t * 0.6).fract() * 900.0 - 150.0;
        self.additive(|| {
            spr_wh(&a.glow, vec2(sheen, 120.0), vec2(80.0, 90.0), 0.0, Color::new(1.0, 1.0, 1.0, 0.35));
        });
        font::center("A NEON ARCADE SHOOTER", lx, 172.0, 2.2, CYAN);

        let page = ((self.scene_t / 7.0) as usize) % 3;
        match page {
            0 => {
                font::center("- SCORE ADVANCE TABLE -", 300.0, 230.0, 2.4, YELLOW);
                font::text("FORMATION   DIVING", 300.0, 268.0, 1.6, Color::new(0.6, 0.6, 0.8, 1.0));
                let fr = ((self.t * 9.0) as usize) % 4;
                let rows: [(&Texture2D, &str, Color); 4] = [
                    (&a.warden[fr], "  400         800", VIOLET),
                    (&a.stinger[fr], "  160         320", GREEN),
                    (&a.drone[fr], "  100         200", MAGENTA),
                    (&a.saucer, "  ???  MYSTERY", RED),
                ];
                for (i, (t, txt, c)) in rows.iter().enumerate() {
                    let y = 310.0 + i as f32 * 66.0;
                    let sz = if i == 3 { 84.0 } else { 58.0 };
                    spr(t, vec2(210.0, y), sz, 0.0, WHITE);
                    font::text(txt, 270.0, y - 8.0, 2.4, *c);
                }
                spr(&a.orb, vec2(210.0, 580.0), 30.0, 0.0, YELLOW);
                font::text("CARRIERS AND SAUCERS DROP POWER-UPS", 250.0, 573.0, 1.8, YELLOW);
            }
            1 => {
                font::center("- TOP PILOTS -", 300.0, 230.0, 2.6, YELLOW);
                let cols = [YELLOW, CYAN, GREEN, MAGENTA, VIOLET];
                for (i, (n, s)) in self.scores.table.iter().enumerate() {
                    let y = 290.0 + i as f32 * 52.0;
                    let c = cols[i % cols.len()];
                    font::text(&format!("{}", i + 1), 150.0, y, 3.0, c);
                    font::text(n, 210.0, y, 3.0, WHITE);
                    font::right(&format!("{s}"), 460.0, y, 3.0, c);
                }
            }
            _ => {
                font::center("- HOW TO PLAY -", 300.0, 230.0, 2.6, YELLOW);
                font::text("KEYBOARD", 215.0, 268.0, 1.6, Color::new(0.6, 0.6, 0.8, 1.0));
                font::text("CONTROLLER", 415.0, 268.0, 1.6, Color::new(0.6, 0.6, 0.8, 1.0));
                let lines = [
                    ("MOVE", "ARROWS/AD", "STICK/DPAD"),
                    ("FIRE", "SPACE/Z", "A / X / RB"),
                    ("NOVA", "X/SHIFT", "B / Y / RT"),
                    ("PAUSE", "P/ENTER", "START"),
                    ("MUSIC", "M", "BACK"),
                    ("SCREEN", "F11", "-"),
                ];
                for (i, (k, kb, pad)) in lines.iter().enumerate() {
                    let y = 292.0 + i as f32 * 34.0;
                    font::right(k, 195.0, y, 2.0, CYAN);
                    font::text(kb, 215.0, y, 2.0, WHITE);
                    font::text(pad, 415.0, y, 2.0, YELLOW);
                }
                font::center("CHAIN KILLS TO RAISE THE MULTIPLIER", 300.0, 530.0, 1.7, ORANGE);
                font::center("GRAB A MAGENTA H TO HYPERWARP", 300.0, 556.0, 1.7, MAGENTA);
            }
        }
        // player ship showcase
        let bob = (self.t * 1.5).sin() * 6.0;
        spr(&a.player, vec2(300.0, 660.0 + bob), 70.0, 0.0, WHITE);
        self.additive(|| {
            for s in [-1.0, 1.0] {
                let noz = vec2(300.0 + s * 5.4, 685.0 + bob);
                spr(&a.glow, noz, 24.0, 0.0, Color::new(0.3, 0.8, 1.0, 0.9));
                spr_wh(&a.spark, noz + vec2(0.0, 14.0), vec2(8.0, 28.0), 0.0, Color::new(0.4, 0.7, 1.0, 0.8));
            }
        });
        let (prompt, footer) = if !self.settings.coin_mode {
            ("PRESS START", "FREE PLAY".to_string())
        } else if self.credits == 0 {
            ("INSERT COIN", "CREDIT 0".to_string())
        } else {
            ("PRESS START", format!("CREDIT {}", self.credits))
        };
        if blink {
            font::center(prompt, 300.0, 725.0, 3.2, YELLOW);
        }
        font::center(&footer, 300.0, 770.0, 1.8, Color::new(0.6, 0.6, 0.8, 1.0));
        if self.pad_name.is_some() {
            font::center("CONTROLLER READY", 300.0, 750.0, 1.6, GREEN);
        }
    }
}

// ───────────────────────── operator setup (hidden service menu) ─────────────────────────

impl Game {
    pub fn debug_operator(&mut self) {
        self.enter_operator();
    }

    /// Test aid: x offset from the player to the boss core (None when no boss).
    pub fn debug_boss_dx(&self) -> Option<f32> {
        self.boss.as_ref().map(|b| b.core().x - self.player.pos.x)
    }

    pub fn debug_boss_hp(&self) -> Option<(i32, i32)> {
        self.boss.as_ref().map(|b| (b.hp, b.max_hp))
    }

    pub fn debug_give(&mut self, what: &str) {
        let k = match what {
            "freeze" => Pow::Freeze,
            _ => Pow::Tractor,
        };
        let pos = self.player.pos;
        self.collect(k, pos);
    }

    /// Screenshots: Operator Setup's update page showing `what`.
    pub fn debug_update(&mut self, what: &str) {
        use crate::update::Phase;
        self.enter_operator();
        self.op_page = OpPage::Update;
        let v = "0.4.0".to_string();
        self.updater.preview(match what {
            "found" => Phase::Found { version: v, notes: vec!["Faster frames everywhere".into(), "Software update in Operator Setup".into(), "Android TV version".into()], size: Some(9_400_000) },
            "downloading" => Phase::Downloading { version: v, got: 5_200_000, total: 9_400_000 },
            "failed" => Phase::Failed { msg: "Couldn't reach GitHub. Check your internet connection and try again.".into() },
            "latest" => Phase::Latest,
            _ => Phase::Checking,
        });
    }

    pub fn debug_shield(&mut self) {
        self.player.shield = true;
    }

    fn enter_operator(&mut self) {
        self.sfx.stop(&self.sfx.ufo);
        // abandon any game in progress and settle all effects
        self.fx.clear();
        self.fx.shake = 0.0;
        self.fx.flash = 0.0;
        self.hitstop = 0.0;
        self.enemies.clear();
        self.eshots.clear();
        self.shots.clear();
        self.caps.clear();
        self.boss = None;
        self.nova_wave = None;
        self.mode = Mode::Swarm;
        self.scene = Scene::Operator;
        self.op_page = OpPage::Main;
        self.op_sel = 0;
        self.op_confirm = None;
        self.op_note.clear();
        self.paused = false;
        self.service_t = -10.0; // must release the buttons before it can re-trigger
        self.sfx.play(&self.sfx.blip, 0.6);
    }

    fn op_back(&mut self) {
        if self.op_page == OpPage::Update {
            self.updater.cancel();
            self.updater.dismiss();
        }
        if self.op_page != OpPage::Main {
            self.op_page = OpPage::Main;
            return;
        }
        self.settings.save();
        self.scene = Scene::Attract;
        self.scene_t = 0.0;
        self.sfx.play(&self.sfx.clear, 0.5);
    }

    fn op_value(&self, i: usize) -> String {
        let s = &self.settings;
        let onoff = |b: bool| if b { "ON".to_string() } else { "OFF".to_string() };
        match i {
            0 => format!("{}", s.lives),
            1 => settings::BONUS[s.bonus].0.to_string(),
            2 => settings::DIFFICULTY[s.difficulty].to_string(),
            3 => settings::SPEED3[s.enemy_speed].to_string(),
            4 => settings::LEVEL3[s.enemy_fire].to_string(),
            5 => settings::LEVEL3[s.drops].to_string(),
            6 => onoff(s.warp),
            7 => onoff(s.continues),
            8 => if s.coin_mode { "1 COIN 1 PLAY".into() } else { "FREE PLAY".into() },
            9 => format!("{:02}", s.start_stage),
            10 => onoff(s.demo_sound),
            11 => format!("{:2}", s.music_vol),
            12 => format!("{:2}", s.sfx_vol),
            13 => onoff(s.crt),
            14 => onoff(s.fullscreen),
            15 => if s.orbit_direct { "DIRECT AIM".into() } else { "ROTATE".into() },
            16 => if s.arcade_shots { "ARCADE".into() } else { "RAPID".into() },
            17 => format!("< {} >", SOUND_NAMES[self.op_sound]),
            20 | 21 if self.op_confirm == Some(i) => "PRESS FIRE TO CONFIRM".into(),
            22 => onoff(s.show_fps),
            23 => match &self.updater.newer {
                Some(v) => format!("V{v} READY"),
                None => format!("V{}", crate::update::CURRENT),
            },
            _ => String::new(),
        }
    }

    fn op_adjust(&mut self, i: usize, dir: i32) {
        let s = &mut self.settings;
        let cyc = |v: usize, n: usize| ((v as i32 + dir).rem_euclid(n as i32)) as usize;
        match i {
            0 => s.lives = (s.lives + dir).clamp(1, 7),
            1 => s.bonus = cyc(s.bonus, settings::BONUS.len()),
            2 => s.difficulty = cyc(s.difficulty, settings::DIFFICULTY.len()),
            3 => s.enemy_speed = cyc(s.enemy_speed, 3),
            4 => s.enemy_fire = cyc(s.enemy_fire, 3),
            5 => s.drops = cyc(s.drops, 3),
            6 => s.warp = !s.warp,
            7 => s.continues = !s.continues,
            8 => {
                s.coin_mode = !s.coin_mode;
                self.credits = 0;
            }
            9 => s.start_stage = ((s.start_stage as i32 + dir - 1).rem_euclid(30) + 1) as u32,
            10 => s.demo_sound = !s.demo_sound,
            11 => s.music_vol = (s.music_vol + dir).clamp(0, 10),
            12 => s.sfx_vol = (s.sfx_vol + dir).clamp(0, 10),
            13 => s.crt = !s.crt,
            14 => s.fullscreen = !s.fullscreen,
            15 => s.orbit_direct = !s.orbit_direct,
            16 => s.arcade_shots = !s.arcade_shots,
            22 => s.show_fps = !s.show_fps,
            17 => self.op_sound = cyc(self.op_sound, SOUND_NAMES.len()),
            _ => return,
        }
        self.sfx.sfx_gain = self.settings.sfx_vol as f32 / 10.0;
        self.sfx.play(&self.sfx.hit, 0.5);
    }

    fn op_play_sound(&self) {
        let x = &self.sfx;
        let s = match self.op_sound {
            0 => &x.shoot,
            1 => &x.eshoot,
            2 => &x.boom,
            3 => &x.big_boom,
            4 => &x.die,
            5 => &x.dive,
            6 => &x.power,
            7 => &x.life,
            8 => &x.hit,
            9 => &x.ufo,
            10 => &x.start,
            11 => &x.warp,
            12 => &x.nova,
            _ => &x.clear,
        };
        x.play(s, 0.8);
    }

    fn update_operator(&mut self, inp: &Input) {
        self.sfx.music(None, 0.0, 1.0 / 120.0);
        match self.op_page {
            OpPage::Update => {
                self.update_page_input(inp);
                return;
            }
            OpPage::Input => {
                if inp.start_pressed && inp.last_input.contains("Start") || inp.service_pressed {
                    self.op_page = OpPage::Main;
                }
                return;
            }
            OpPage::Books => {
                if inp.nova_pressed || inp.fire_pressed || inp.start_pressed {
                    self.op_page = OpPage::Main;
                }
                return;
            }
            OpPage::Main => {}
        }
        let n = OP_ITEMS.len();
        if inp.up_pressed {
            self.op_sel = (self.op_sel + n - 1) % n;
            self.op_confirm = None;
        }
        if inp.down_pressed {
            self.op_sel = (self.op_sel + 1) % n;
            self.op_confirm = None;
        }
        if inp.left_pressed {
            self.op_adjust(self.op_sel, -1);
        }
        if inp.right_pressed {
            self.op_adjust(self.op_sel, 1);
        }
        if inp.nova_pressed {
            self.op_back();
            return;
        }
        if inp.fire_pressed || inp.start_pressed {
            match self.op_sel {
                17 => self.op_play_sound(),
                18 => self.op_page = OpPage::Input,
                19 => self.op_page = OpPage::Books,
                20 | 21 => {
                    if self.op_confirm == Some(self.op_sel) {
                        if self.op_sel == 20 {
                            self.scores = Scores::reset();
                            self.op_note = "HIGH SCORES CLEARED".into();
                        } else {
                            let keep = self.settings.clone();
                            self.settings = Settings::default();
                            self.settings.games = keep.games;
                            self.settings.play_secs = keep.play_secs;
                            self.settings.coins = keep.coins;
                            self.settings.continues_used = keep.continues_used;
                            self.op_note = "DEFAULTS RESTORED".into();
                        }
                        self.op_confirm = None;
                        self.sfx.play(&self.sfx.power, 0.6);
                    } else {
                        self.op_confirm = Some(self.op_sel);
                    }
                }
                23 => {
                    self.op_page = OpPage::Update;
                    // opening the page checks straight away (unless something is already running)
                    if !self.updater.busy() {
                        self.updater.check();
                    }
                }
                24 => self.op_back(),
                i => self.op_adjust(i, 1),
            }
        }
    }

    fn draw_operator(&self) {
        // classic service-mode look, rendered with the game's own type and glow
        draw_rectangle(0.0, 0.0, W, H, Color::new(0.01, 0.02, 0.08, 0.92));
        for i in 0..20 {
            let y = i as f32 * 40.0;
            draw_line(0.0, y, W, y, 1.0, Color::new(0.1, 0.2, 0.5, 0.12));
        }
        let dim = Color::new(0.55, 0.6, 0.8, 1.0);
        font::center("OPERATOR SETUP", 300.0, 26.0, 4.0, YELLOW);
        font::center("STARHIVE  SERVICE MODE", 300.0, 62.0, 1.6, dim);
        draw_rectangle(30.0, 82.0, W - 60.0, 2.0, Color::new(0.3, 0.5, 1.0, 0.6));

        match self.op_page {
            OpPage::Main => {
                let blink = (self.t * 5.0).sin() > -0.3;
                for (i, name) in OP_ITEMS.iter().enumerate() {
                    let y = 96.0 + i as f32 * 24.6;
                    let sel = i == self.op_sel;
                    if sel {
                        draw_rectangle(24.0, y - 4.0, W - 48.0, 22.0, Color::new(0.2, 0.35, 0.9, 0.3));
                        if blink {
                            font::text(">", 32.0, y, 2.0, YELLOW);
                        }
                    }
                    let c = if i >= 17 && i != 22 { CYAN } else if sel { WHITE } else { Color::new(0.8, 0.84, 0.95, 1.0) };
                    font::text(name, 56.0, y, 2.0, c);
                    let v = self.op_value(i);
                    let vc = if self.op_confirm == Some(i) { RED } else if sel { YELLOW } else { GREEN };
                    font::right(&v, W - 40.0, y, 2.0, vc);
                    if i == 11 || i == 12 {
                        let lv = if i == 11 { self.settings.music_vol } else { self.settings.sfx_vol };
                        for k in 0..10 {
                            let on = k < lv;
                            let f = k as f32 / 9.0;
                            let c = if on { Color::new(0.3 + f * 0.7, 1.0 - f * 0.5, 0.4, 1.0) } else { Color::new(0.2, 0.25, 0.4, 0.6) };
                            draw_rectangle(W - 230.0 + k as f32 * 15.0, y + 1.0, 11.0, 12.0, c);
                        }
                    }
                }
                draw_rectangle(30.0, 718.0, W - 60.0, 2.0, Color::new(0.3, 0.5, 1.0, 0.6));
                font::center("UP/DOWN SELECT   LEFT/RIGHT CHANGE", 300.0, 730.0, 1.6, dim);
                font::center("FIRE ACTIVATE    B / ESC  SAVE AND EXIT", 300.0, 752.0, 1.6, dim);
                if !self.op_note.is_empty() {
                    font::center(&self.op_note, 300.0, 776.0, 1.8, ORANGE);
                }
            }
            OpPage::Input => {
                font::center("INPUT TEST", 300.0, 110.0, 3.0, CYAN);
                let (sx, sy, fire, last, held, pad) = &self.input_view;
                font::center(pad.as_deref().unwrap_or("NO CONTROLLER DETECTED"), 300.0, 150.0, 1.8, if pad.is_some() { GREEN } else { RED });
                // stick plot
                let c = vec2(300.0, 290.0);
                draw_rectangle_lines(c.x - 90.0, c.y - 90.0, 180.0, 180.0, 2.0, dim);
                draw_line(c.x - 90.0, c.y, c.x + 90.0, c.y, 1.0, Color::new(0.4, 0.4, 0.6, 0.5));
                draw_line(c.x, c.y - 90.0, c.x, c.y + 90.0, 1.0, Color::new(0.4, 0.4, 0.6, 0.5));
                let dot = c + vec2(*sx, -*sy) * 85.0;
                self.additive(|| spr(&self.art.glow, dot, 40.0, 0.0, YELLOW));
                draw_circle(dot.x, dot.y, 6.0, YELLOW);
                font::center(&format!("STICK X {:+.2}   Y {:+.2}", sx, sy), 300.0, 400.0, 2.0, WHITE);
                font::center(if *fire { "FIRE  ON" } else { "FIRE  OFF" }, 300.0, 432.0, 2.4, if *fire { GREEN } else { dim });
                font::center("HELD:", 300.0, 476.0, 1.8, dim);
                let held_txt = if held.is_empty() { "-".to_string() } else { held.join(" ").to_uppercase() };
                for (k, chunk) in held_txt.as_bytes().chunks(44).enumerate() {
                    font::center(&String::from_utf8_lossy(chunk), 300.0, 500.0 + k as f32 * 20.0, 1.6, WHITE);
                }
                font::center("LAST:", 300.0, 570.0, 1.8, dim);
                font::center(&last.to_uppercase(), 300.0, 594.0, 2.0, YELLOW);
                font::center("PRESS START (OR F2) TO RETURN", 300.0, 740.0, 1.8, dim);
            }
            OpPage::Update => self.draw_update_page(dim),
            OpPage::Books => {
                font::center("BOOKKEEPING", 300.0, 110.0, 3.0, CYAN);
                let s = &self.settings;
                let hrs = (s.play_secs / 3600.0) as u64;
                let mins = ((s.play_secs % 3600.0) / 60.0) as u64;
                let avg = if s.games > 0 { s.play_secs / s.games as f64 } else { 0.0 };
                let rows = [
                    ("GAMES PLAYED", format!("{}", s.games)),
                    ("TOTAL PLAY TIME", format!("{hrs}H {mins:02}M")),
                    ("AVERAGE GAME", format!("{}M {:02}S", (avg / 60.0) as u64, (avg % 60.0) as u64)),
                    ("COINS INSERTED", format!("{}", s.coins)),
                    ("CONTINUES USED", format!("{}", s.continues_used)),
                    ("HIGH SCORE", format!("{}", self.scores.best())),
                ];
                for (i, (k, v)) in rows.iter().enumerate() {
                    let y = 180.0 + i as f32 * 48.0;
                    font::text(k, 70.0, y, 2.2, WHITE);
                    font::right(v, W - 70.0, y, 2.2, GREEN);
                }
                font::center("PRESS FIRE TO RETURN", 300.0, 740.0, 1.8, dim);
            }
        }
    }
}

// ───────────────────────── software update (operator setup) ─────────────────────────

/// Words wrapped to lines of at most `n` characters.
fn wrap_words(t: &str, n: usize) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for w in t.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > n {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

impl Game {
    /// Once a frame, from the main loop: an installed update closes the game.
    pub fn poll_updater(&mut self) {
        if self.updater.poll() == crate::update::Phase::Restarting {
            self.settings.save();
            self.quit = true;
        }
    }

    fn update_page_input(&mut self, inp: &Input) {
        use crate::update::Phase;
        let go = inp.fire_pressed || inp.start_pressed;
        match self.updater.phase() {
            Phase::Found { size, .. } => {
                if go {
                    if self.updater.kind.can_install() && size.is_some() {
                        self.updater.install();
                    } else {
                        crate::update::open_page(&crate::update::release_page());
                    }
                    self.sfx.play(&self.sfx.blip, 0.6);
                } else if inp.nova_pressed {
                    self.op_back();
                }
            }
            Phase::Downloading { .. } => {
                if inp.nova_pressed {
                    self.updater.cancel();
                }
            }
            Phase::Installing { .. } | Phase::Restarting => {}
            Phase::Failed { .. } => {
                if inp.fire_pressed {
                    self.updater.check();
                } else if inp.start_pressed {
                    crate::update::open_page(&crate::update::release_page());
                } else if inp.nova_pressed {
                    self.op_back();
                }
            }
            Phase::Latest | Phase::Idle | Phase::Checking => {
                if go || inp.nova_pressed {
                    self.op_back();
                }
            }
        }
    }

    fn draw_update_page(&self, dim: Color) {
        use crate::update::Phase;
        font::center("SOFTWARE UPDATE", 300.0, 110.0, 3.0, CYAN);
        font::center(&format!("INSTALLED VERSION {}", crate::update::CURRENT), 300.0, 156.0, 2.0, WHITE);
        let mut y = 186.0;
        for l in wrap_words(&self.updater.kind.how().to_uppercase(), 44) {
            font::center(&l, 300.0, y, 1.6, dim);
            y += 18.0;
        }
        let blink = (self.t * 4.0).sin() > -0.2;
        let mut keys: Vec<(&str, Color)> = vec![];
        let body = 280.0;
        match self.updater.phase() {
            Phase::Idle | Phase::Checking => {
                if blink {
                    font::center("CHECKING GITHUB...", 300.0, body + 60.0, 2.6, YELLOW);
                }
                keys.push(("B / ESC  BACK", dim));
            }
            Phase::Latest => {
                font::center("YOU HAVE THE NEWEST VERSION", 300.0, body + 60.0, 2.4, GREEN);
                keys.push(("FIRE OR B  BACK", dim));
            }
            Phase::Found { version, notes, size } => {
                font::center(&format!("VERSION {version} IS READY"), 300.0, body, 3.0, YELLOW);
                let mut ny = body + 56.0;
                font::center("WHAT'S NEW", 300.0, ny, 1.8, dim);
                ny += 30.0;
                for n in notes.iter().take(4) {
                    for (k, l) in wrap_words(&n.to_uppercase(), 40).into_iter().take(2).enumerate() {
                        font::text(if k == 0 { "*" } else { " " }, 60.0, ny, 1.8, CYAN);
                        font::text(&l, 84.0, ny, 1.8, WHITE);
                        ny += 22.0;
                    }
                    ny += 8.0;
                }
                let can = self.updater.kind.can_install() && size.is_some();
                if let (true, Some(sz)) = (can, size) {
                    font::center(&format!("DOWNLOAD {}", mb(sz)), 300.0, 600.0, 1.8, dim);
                    keys.push(("FIRE  UPDATE NOW", GREEN));
                } else {
                    keys.push(("FIRE  OPEN DOWNLOAD PAGE", GREEN));
                }
                keys.push(("B / ESC  LATER", dim));
            }
            Phase::Downloading { version, got, total } => {
                font::center(&format!("DOWNLOADING VERSION {version}"), 300.0, body + 30.0, 2.2, YELLOW);
                let f = if total > 0 { got as f32 / total as f32 } else { 0.0 };
                let (bx, by, bw, bh) = (80.0, body + 80.0, W - 160.0, 22.0);
                draw_rectangle_lines(bx - 3.0, by - 3.0, bw + 6.0, bh + 6.0, 2.0, dim);
                let segs = 30;
                for k in 0..((f * segs as f32) as i32) {
                    let t = k as f32 / (segs - 1) as f32;
                    draw_rectangle(bx + k as f32 * bw / segs as f32, by, bw / segs as f32 - 2.0, bh, Color::new(0.2 + 0.6 * t, 1.0 - 0.4 * t, 0.9, 1.0));
                }
                let txt = if total > 0 { format!("{:.0}%   {} OF {}", f * 100.0, mb(got), mb(total)) } else { mb(got) };
                font::center(&txt, 300.0, by + 46.0, 2.0, WHITE);
                keys.push(("B / ESC  CANCEL", dim));
            }
            Phase::Installing { version, note } => {
                font::center(&format!("INSTALLING VERSION {version}"), 300.0, body + 30.0, 2.2, YELLOW);
                if blink {
                    font::center(&note.to_uppercase().replace('…', "..."), 300.0, body + 80.0, 2.0, WHITE);
                }
            }
            Phase::Restarting => {
                font::center("RESTARTING...", 300.0, body + 60.0, 3.0, GREEN);
            }
            Phase::Failed { msg } => {
                font::center("UPDATE FAILED", 300.0, body, 3.0, RED);
                let mut ny = body + 50.0;
                for l in wrap_words(&msg.to_uppercase(), 40) {
                    font::center(&l, 300.0, ny, 1.8, WHITE);
                    ny += 22.0;
                }
                keys.push(("FIRE  TRY AGAIN", GREEN));
                if !cfg!(target_os = "android") {
                    keys.push(("START  DOWNLOAD PAGE", dim));
                }
                keys.push(("B / ESC  BACK", dim));
            }
        }
        draw_rectangle(30.0, 670.0, W - 60.0, 2.0, Color::new(0.3, 0.5, 1.0, 0.6));
        for (k, (t, c)) in keys.iter().enumerate() {
            font::center(t, 300.0, 690.0 + k as f32 * 24.0, 1.9, *c);
        }
    }
}
