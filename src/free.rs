//! When the grid tears: free flight, Breach stages, OVERDRIVE, and the bosses
//! that break the rules half-way through. Also the Warden's capture beam.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum BossKind {
    Queen,
    Leviathan,
    Citadel,
}

/// Dropped by kills in free flight; gone in a few seconds unless collected.
pub(super) struct Gem {
    pub pos: Vec2,
    pub vel: Vec2,
    pub t: f32,
}

pub(super) const GEM_LIFE: f32 = 3.4;
pub(super) const BREACH_SECS: f32 = 40.0;
const CITADEL_GUNS: [Vec2; 4] = [Vec2::new(-98.0, 26.0), Vec2::new(98.0, 26.0), Vec2::new(-172.0, 12.0), Vec2::new(172.0, 12.0)];
const PORTS: [f32; 2] = [58.0, 138.0];
pub(super) const BEAM_WARN: f32 = 1.1;
pub(super) const BEAM_END: f32 = 2.5;

pub(super) fn turn(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

impl Boss {
    pub(super) fn plate_pos(&self, i: usize) -> Vec2 {
        if self.kind == BossKind::Leviathan {
            return self.segs[i];
        }
        let a = self.t * 0.7 + i as f32 * TAU / self.plates.len() as f32;
        self.core() + vec2(a.cos(), a.sin()) * 78.0
    }
    pub(super) fn plate_ang(&self, i: usize) -> f32 {
        self.t * 0.7 + i as f32 * TAU / self.plates.len() as f32 + PI / 2.0
    }
    pub(super) fn pod_pos(&self, i: usize) -> Vec2 {
        if self.kind == BossKind::Citadel {
            return self.pos + turn(CITADEL_GUNS[i], self.face);
        }
        let s = if i == 0 { -1.0 } else { 1.0 };
        self.pos + vec2(s * 112.0, 18.0 + (self.t * 2.0 + i as f32).sin() * 6.0)
    }
    pub(super) fn core(&self) -> Vec2 {
        let o = match self.kind {
            BossKind::Queen => 6.0,
            BossKind::Leviathan => 14.0,
            BossKind::Citadel => 36.0,
        };
        self.pos + turn(vec2(0.0, o), self.face)
    }
    pub(super) fn ports(&self) -> [Vec2; 2] {
        let x = PORTS[self.pair];
        [self.pos + turn(vec2(-x, 46.0), self.face), self.pos + turn(vec2(x, 46.0), self.face)]
    }
    pub(super) fn beaming(&self) -> bool {
        self.kind == BossKind::Citadel && self.beam > BEAM_WARN && self.beam < BEAM_END
    }
    pub(super) fn name(&self) -> &'static str {
        match self.kind {
            BossKind::Queen => "HIVE QUEEN",
            BossKind::Leviathan => "LEVIATHAN",
            BossKind::Citadel => "THE CITADEL",
        }
    }
    pub(super) fn hint_text(&self) -> (&'static str, &'static str) {
        match (self.kind, self.rift) {
            (BossKind::Queen, false) => ("TARGET THE CORE", "BREAK THE ARMOUR RING, THEN SHOOT THE RED EYE"),
            (BossKind::Leviathan, false) => ("CUT IT DOWN", "BREAK SEGMENTS FOR BIG DAMAGE, OR AIM FOR THE MAW"),
            (BossKind::Citadel, false) => ("DESTROY THE GUNS", "THE BLAST DOORS JAM OPEN WHEN ALL FOUR ARE GONE"),
            _ => ("THE GRID IS TORN", "FLY ANYWHERE - AIM ANYWHERE"),
        }
    }
    /// Does the boss itself (hull, coils or beams) touch the ship?
    pub(super) fn touches(&self, p: Vec2) -> bool {
        if self.dying > 0.0 {
            return false;
        }
        match self.kind {
            BossKind::Queen => self.pos.distance(p) < 66.0,
            BossKind::Leviathan => self.pos.distance(p) < 38.0 || self.segs.iter().any(|s| s.distance(p) < 25.0),
            BossKind::Citadel => {
                let q = turn(p - self.pos, -self.face);
                let hull = q.x.abs() < 205.0 && q.y > -60.0 && q.y < 52.0;
                let f = turn(vec2(0.0, 1.0), self.face);
                hull || self.beaming()
                    && self.ports().iter().any(|&o| {
                        let r = p - o;
                        r.dot(f) > 0.0 && r.perp_dot(f).abs() < 19.0
                    })
            }
        }
    }
}

impl Game {
    pub fn is_free(&self) -> bool {
        self.free
    }

    /// Tear the grid open: walls retract and the ship can fly and aim anywhere.
    pub(super) fn open_free(&mut self) {
        self.free = true;
        self.fly_v = Vec2::ZERO;
        self.heading = vec2(0.0, -1.0);
        self.player.invuln = self.player.invuln.max(1.6);
        self.eshots.clear();
        self.shots.clear();
        self.gems.clear();
        self.shards = 0;
        self.fx.flash = 0.9;
        self.fx.shake = 14.0;
        self.sfx.play(&self.sfx.nova, 0.9);
        self.rumble.push((1.0, 0.7, 600));
        for i in 0..9 {
            let x = 300.0 + (i as f32 - 4.0) * 60.0;
            self.grid.punch(vec2(x, 300.0 + (i % 3) as f32 * 90.0), 620.0, 190.0);
        }
    }

    pub(super) fn close_free(&mut self) {
        if !self.free {
            return;
        }
        self.free = false;
        self.player.x = self.player.pos.x.clamp(30.0, W - 30.0);
        self.player.y = self.player.pos.y;
        self.player.vx = 0.0;
        self.player.vy = 0.0;
        self.grid.punch(vec2(300.0, 400.0), 700.0, 420.0);
    }

    /// Twin-stick flight. Without an aim input, holding fire picks the nearest target.
    pub(super) fn fly(&mut self, dt: f32, inp: &Input) {
        let half = self.arena - 22.0;
        let mut aim = inp.aim2;
        let mut assisted = false;
        if aim == Vec2::ZERO && inp.mouse_down {
            aim = (self.mouse - self.player.pos).normalize_or_zero();
        }
        if aim == Vec2::ZERO && inp.fire {
            assisted = true;
            let p = self.player.pos;
            let near = self
                .enemies
                .iter()
                .filter(|e| !e.dead && !e.ghost())
                .map(|e| e.pos + e.vel * (e.pos.distance(p) / 900.0))
                .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)));
            let boss = self.boss.as_ref().filter(|b| b.dying <= 0.0).map(|b| b.core());
            let pick = match (near, boss) {
                (Some(n), Some(b)) => Some(if n.distance(p) < 170.0 { n } else { b }),
                (n, b) => n.or(b),
            };
            aim = pick.map(|q| (q - p).normalize_or_zero()).unwrap_or(self.heading);
        }
        let p = &mut self.player;
        let want = inp.move2.clamp_length_max(1.0) * 345.0;
        self.fly_v += (want - self.fly_v) * (1.0 - (-dt * 11.0).exp());
        p.pos += self.fly_v * dt;
        p.pos.x = p.pos.x.clamp(300.0 - half, 300.0 + half);
        p.pos.y = p.pos.y.clamp(26.0, H - 26.0);
        p.x = p.pos.x;
        let face = if aim != Vec2::ZERO { aim } else if self.fly_v.length() > 40.0 { self.fly_v.normalize() } else { self.heading };
        let a = self.heading.y.atan2(self.heading.x);
        let d = wrap(face.y.atan2(face.x) - a);
        let na = a + d * (1.0 - (-dt * 20.0).exp());
        self.heading = vec2(na.cos(), na.sin());
        p.bank += ((d * 0.35).clamp(-0.3, 0.3) - p.bank) * (1.0 - (-dt * 10.0).exp());
        p.cd -= dt;
        if aim != Vec2::ZERO && p.cd <= 0.0 && self.phase == Phase::Active {
            // aiming yourself fires faster than letting the ship pick targets
            p.cd = if assisted { 0.155 } else { 0.088 };
            let side = vec2(-aim.y, aim.x);
            let arms: &[(f32, f32)] = match p.weapon {
                Weapon::Spread => &[(-8.0, -0.12), (0.0, 0.0), (8.0, 0.12)],
                _ => &[(-6.0, -0.012), (6.0, 0.012)],
            };
            for &(o, r) in arms {
                self.shots.push(Shot { pos: p.pos + aim * 20.0 + side * o, vel: turn(aim, r) * 940.0, orbit: false });
            }
            self.sfx.play(&self.sfx.shoot, 0.15);
        }
        self.try_nova(inp);
    }

    // ───────────────────────── hunters ─────────────────────────

    fn hunter(&mut self, kind: Kind, pos: Vec2, wait: f32) -> &mut Enemy {
        let mut e = Enemy::new(kind, 0);
        let half = self.arena - 30.0;
        e.pos = vec2(pos.x.clamp(300.0 - half, 300.0 + half), pos.y.clamp(30.0, H - 30.0));
        e.prev = e.pos;
        e.st = St::Rift;
        e.timer = wait;
        e.delay = wait;
        e.th = gen_range(0.0, TAU);
        e.hp = match kind {
            Kind::Warden => 4,
            Kind::Saucer => 16,
            _ => 1,
        };
        self.enemies.push(e);
        self.enemies.last_mut().unwrap()
    }

    /// Somewhere along the arena edge, away from the player.
    fn edge(&self) -> Vec2 {
        let half = self.arena - 36.0;
        for _ in 0..8 {
            let p = match gen_range(0, 4) {
                0 => vec2(300.0 + gen_range(-half, half), 40.0),
                1 => vec2(300.0 + gen_range(-half, half), H - 40.0),
                2 => vec2(300.0 - half, gen_range(40.0, H - 40.0)),
                _ => vec2(300.0 + half, gen_range(40.0, H - 40.0)),
            };
            if p.distance(self.player.pos) > 175.0 {
                return p;
            }
        }
        vec2(300.0, if self.player.pos.y > 400.0 { 40.0 } else { H - 40.0 })
    }

    fn wave(&mut self, k: f32) {
        let n = k as i32;
        let pp = self.player.pos;
        let pick = gen_range(0.0, 1.0);
        if k > 1.4 && pick < 0.12 && self.enemies.iter().filter(|e| e.kind == Kind::Saucer).count() < 2 {
            let p = self.edge().lerp(vec2(300.0, 400.0), 0.45);
            self.hunter(Kind::Saucer, p, 1.2);
        } else if k > 0.8 && pick < 0.28 {
            for _ in 0..1 + n / 3 {
                let p = self.edge();
                self.hunter(Kind::Warden, p, 0.9);
            }
        } else if pick < 0.48 {
            for _ in 0..(3 + n / 2).min(9) {
                let p = self.edge();
                self.hunter(Kind::Stinger, p, 0.8);
            }
        } else if k > 1.0 && pick < 0.62 {
            // a rank of lancers sweeping the arena
            let across = gen_range(0, 2) == 0;
            let m = (5 + n / 2).min(11);
            let half = self.arena - 40.0;
            for i in 0..m {
                let f = (i as f32 + 0.5) / m as f32;
                let (p, v) = if across {
                    let s = if pp.x > 300.0 { -1.0 } else { 1.0 };
                    (vec2(300.0 + s * half, 40.0 + f * (H - 80.0)), vec2(-s, 0.0))
                } else {
                    let s = if pp.y > 400.0 { -1.0 } else { 1.0 };
                    (vec2(300.0 - half + f * half * 2.0, 400.0 + s * 360.0), vec2(0.0, -s))
                };
                let e = self.hunter(Kind::Drone, p, 1.0);
                e.carrier = true;
                e.vel = v * (190.0 + k * 9.0);
            }
        } else if k > 0.5 && pick < 0.76 {
            // a ring closing in, with a gap to escape through
            let m = (9 + n).min(18);
            let gap = gen_range(0.0, TAU);
            for i in 0..m {
                let a = gap + 0.6 + (TAU - 1.2) * i as f32 / (m - 1) as f32;
                self.hunter(Kind::Drone, pp + vec2(a.cos(), a.sin()) * 250.0, 1.1);
            }
        } else {
            let c = self.edge();
            for _ in 0..(5 + n).min(16) {
                let o = vec2(gen_range(-60.0, 60.0), gen_range(-60.0, 60.0));
                self.hunter(Kind::Drone, c + o, 0.7);
            }
        }
        self.sfx.play(&self.sfx.dive, 0.25);
    }

    pub(super) fn setup_breach(&mut self) {
        self.breach_t = BREACH_SECS;
        self.over_t = 0.0;
        self.spawn_t = 1.2;
        self.torn = false;
        self.slots.clear();
        if self.overdrive {
            return;
        }
        for r in 0..4 {
            for c in 0..8 {
                let kind = [Kind::Warden, Kind::Stinger, Kind::Drone, Kind::Drone][r];
                if r == 0 && !(2..6).contains(&c) {
                    continue;
                }
                let slot = self.slots.len();
                self.slots.push(vec2(c as f32 - 3.5, r as f32));
                let mut e = Enemy::new(kind, slot);
                e.st = St::Home;
                e.pos = vec2(300.0 + (c as f32 - 3.5) * 90.0, -60.0 - r as f32 * 40.0);
                e.prev = e.pos;
                self.enemies.push(e);
            }
        }
    }

    pub(super) fn breach_ai(&mut self, dt: f32) {
        self.form_t += dt;
        let sway = (self.form_t * 0.9).sin() * 30.0;
        self.slots_world = self.slots.iter().map(|s| vec2(300.0 + s.x * 52.0 + sway, 130.0 + s.y * 46.0)).collect();
        if self.phase != Phase::Active {
            return;
        }
        if !self.torn {
            // a formation that looks like any other, until the grid gives way
            let first = self.overdrive || self.phase_t > 3.2 || self.enemies.len() < self.slots.len() - 3;
            if first {
                self.torn = true;
                self.open_free();
                self.fx.popup(vec2(300.0, 360.0), if self.overdrive { "OVERDRIVE".into() } else { "GRID BREACH".into() }, WHITE);
                for e in &mut self.enemies {
                    let out = (e.pos - vec2(300.0, 200.0)).normalize_or_zero();
                    e.st = St::Hunt;
                    e.vel = out * 420.0;
                    e.path = None;
                    e.hp = if e.kind == Kind::Warden { 4 } else { 1 };
                }
            }
            return;
        }
        if !self.player.alive {
            return;
        }
        self.over_t += dt;
        let k = if self.overdrive { 1.2 + self.over_t / 14.0 } else { (2.6 + self.d() * 0.16 + self.over_t / 7.0).min(12.0) };
        self.spawn_t -= dt;
        let cap = if self.overdrive { 84 } else { 56 };
        if self.spawn_t <= 0.0 && self.enemies.len() < cap {
            self.spawn_t = (1.7 - k * 0.11).max(0.6);
            self.wave(k);
        }
        if !self.overdrive {
            self.breach_t -= dt;
            if self.breach_t <= 0.0 {
                // sealed: everything left is swept away
                let m = self.multiplier();
                self.bonus = 2000 + 500 * m;
                self.add_score(self.bonus, false);
                for e in &mut self.enemies {
                    e.dead = true;
                    self.fx.explode(e.pos, CYAN, 0.6);
                }
                self.gems.clear();
                self.close_free();
                self.phase = Phase::Clear;
                self.phase_t = 0.0;
                self.sfx.play(&self.sfx.clear, 0.6);
                if self.debug_log {
                    println!("STAGE {:02} Breach sealed x{m} would-be-hits {}", self.stage, self.hits_taken);
                }
                self.hits_taken = 0;
            }
        }
    }

    /// Each species hunts in its own way.
    pub(super) fn hunt(&mut self, dt: f32) {
        if !self.enemies.iter().any(|e| matches!(e.st, St::Hunt | St::Rift)) {
            return;
        }
        let pp = self.player.pos;
        let alive = self.player.alive;
        let half = self.arena - 20.0;
        let k = if self.overdrive { (self.over_t / 60.0).min(3.0) } else { (self.d() * 0.05).min(1.0) };
        let spd = self.settings.speed_mul() * (1.0 + k * 0.22);
        let at: Vec<(Vec2, bool)> = self.enemies.iter().map(|e| (e.pos, e.st == St::Hunt && !e.dead)).collect();
        let shots: Vec<(Vec2, Vec2)> = self.shots.iter().map(|s| (s.pos, s.vel.normalize_or_zero())).collect();
        let mut burst = vec![];
        for (i, e) in self.enemies.iter_mut().enumerate() {
            if e.st == St::Rift {
                e.timer -= dt;
                e.scale = 0.2 + 0.8 * (1.0 - e.timer / e.delay.max(0.01)).clamp(0.0, 1.0);
                if e.timer <= 0.0 {
                    e.st = St::Hunt;
                    e.scale = 1.0;
                    e.timer = 0.0;
                }
                continue;
            }
            if e.st != St::Hunt {
                continue;
            }
            e.timer += dt;
            e.scale = if e.mini { 0.62 } else { 1.0 };
            let to = if alive { (pp - e.pos).normalize_or_zero() } else { turn(vec2(1.0, 0.0), e.th + e.timer) };
            match e.kind {
                Kind::Drone if e.carrier => {
                    // lancer: straight lines, wall to wall
                }
                Kind::Drone => {
                    let w = turn(to, (e.timer * 2.6 + e.th).sin() * 0.7);
                    let v = if e.mini { 255.0 } else { 200.0 } * spd;
                    e.vel += (w * v - e.vel) * (1.0 - (-dt * 2.6).exp());
                }
                Kind::Stinger => {
                    e.vel += (to * 215.0 * spd - e.vel) * (1.0 - (-dt * 2.2).exp());
                    // slips sideways out of the line of fire
                    for &(sp, sd) in &shots {
                        let r = e.pos - sp;
                        let along = r.dot(sd);
                        let off = r.perp_dot(sd);
                        if along > 0.0 && along < 130.0 && off.abs() < 26.0 {
                            let away = vec2(sd.y, -sd.x) * if off >= 0.0 { 1.0 } else { -1.0 };
                            e.vel += away * 2100.0 * dt;
                            break;
                        }
                    }
                    e.vel = e.vel.clamp_length_max(300.0 * spd);
                }
                Kind::Warden => e.vel += (to * 104.0 * spd - e.vel) * (1.0 - (-dt * 1.6).exp()),
                _ => {
                    // gravity well: drifts, bends shots, and bursts if left alone
                    let drift = turn(vec2(26.0, 0.0), e.th + e.timer * 0.4);
                    e.vel += (drift - e.vel) * (1.0 - (-dt * 1.0).exp());
                    if e.timer > 11.0 {
                        burst.push(i);
                    }
                }
            }
            for (j, &(q, live)) in at.iter().enumerate() {
                let r = e.pos - q;
                let d2 = r.length_squared();
                if j != i && live && d2 < 900.0 && d2 > 0.01 && !e.carrier {
                    e.vel += r / d2.sqrt() * (30.0 - d2.sqrt()) * 26.0 * dt;
                }
            }
            e.pos += e.vel * dt;
            if (e.pos.x - 300.0).abs() > half {
                e.pos.x = e.pos.x.clamp(300.0 - half, 300.0 + half);
                e.vel.x = -e.vel.x;
            }
            if e.pos.y < 20.0 || e.pos.y > H - 20.0 {
                e.pos.y = e.pos.y.clamp(20.0, H - 20.0);
                e.vel.y = -e.vel.y;
            }
            if e.kind != Kind::Saucer {
                e.face += wrap(art::angle_down(e.vel.normalize_or_zero()) - e.face) * (1.0 - (-dt * 9.0).exp());
            }
        }
        for i in burst {
            let p = self.enemies[i].pos;
            self.enemies[i].dead = true;
            self.fx.explode(p, RED, 2.0);
            self.sfx.play(&self.sfx.big_boom, 0.5);
            for j in 0..7 {
                let e = self.hunter(Kind::Drone, p, 0.05);
                e.mini = true;
                e.vel = turn(vec2(300.0, 0.0), j as f32 * TAU / 7.0);
            }
        }
        // wells bend everything that passes
        let wells: Vec<Vec2> = self.enemies.iter().filter(|e| e.st == St::Hunt && e.kind == Kind::Saucer && !e.dead).map(|e| e.pos).collect();
        for w in wells {
            for s in &mut self.shots {
                let r = w - s.pos;
                let d = r.length().max(24.0);
                if d < 210.0 {
                    let v = s.vel.length();
                    s.vel = (s.vel + r / d * 5200.0 * (1.0 - d / 210.0) * dt).normalize_or_zero() * v;
                }
            }
            let r = w - self.player.pos;
            let d = r.length().max(1.0);
            if d < 230.0 && alive && self.free {
                self.fly_v += r / d * 520.0 * (1.0 - d / 230.0) * dt;
            }
            self.grid.pull(w, 2600.0, 170.0, dt);
        }
    }

    pub(super) fn drop_gems(&mut self, pos: Vec2, n: i32) {
        for _ in 0..n {
            let a = gen_range(0.0, TAU);
            self.gems.push(Gem { pos, vel: vec2(a.cos(), a.sin()) * gen_range(30.0, 130.0), t: 0.0 });
        }
    }

    pub(super) fn update_gems(&mut self, dt: f32) {
        let (pp, alive) = (self.player.pos, self.player.alive);
        let half = self.arena - 12.0;
        let mut got = 0;
        self.gems.retain_mut(|g| {
            g.t += dt;
            let to = pp - g.pos;
            let d = to.length();
            if alive && d < 105.0 {
                g.vel += to / d.max(1.0) * 2600.0 * dt;
            }
            g.vel *= (-dt * 2.4).exp();
            g.pos += g.vel * dt;
            g.pos.x = g.pos.x.clamp(300.0 - half, 300.0 + half);
            g.pos.y = g.pos.y.clamp(12.0, H - 12.0);
            if alive && d < 24.0 {
                got += 1;
                return false;
            }
            g.t < GEM_LIFE
        });
        if got > 0 {
            let was = self.multiplier();
            self.shards += got;
            self.score += 10 * got * was;
            self.sfx.play(&self.sfx.blip, 0.10);
            let now = self.multiplier();
            if now > was && now % 5 == 0 {
                self.fx.popup(pp - vec2(0.0, 34.0), format!("X{now}"), GREEN);
                self.sfx.play(&self.sfx.power, 0.35);
            }
        }
    }

    // ───────────────────────── capture beam ─────────────────────────

    /// A lone Warden stops overhead and tries to take the ship.
    pub(super) fn beam_ai(&mut self, dt: f32) {
        let pp = self.player.pos;
        let can = self.player.alive && self.player.invuln <= 0.0 && !self.god && self.phase == Phase::Active;
        let mut taken = false;
        for e in self.enemies.iter_mut().filter(|e| e.st == St::Beam && !e.dead) {
            e.timer += dt;
            let goal = vec2(e.vel.x, 400.0);
            if e.timer < 1.5 {
                e.pos += (goal - e.pos) * (1.0 - (-dt * 3.2).exp());
            }
            if (1.5..4.3).contains(&e.timer) {
                let r = pp - e.pos;
                if can && !taken && r.y > 40.0 && r.x.abs() < 12.0 + r.y * 0.17 {
                    if self.player.shield || self.player.dual {
                        // protected ships shrug it off
                        continue;
                    }
                    taken = true;
                    e.captive = true;
                    e.timer = 4.3;
                }
            }
            if e.timer >= 4.3 {
                if e.captive {
                    e.st = St::Home;
                } else {
                    let p = e.pos;
                    let ctrl = [p, p + vec2(0.0, 60.0), vec2(pp.x, 560.0), vec2(pp.x, 700.0), vec2(pp.x, 780.0), vec2(pp.x, 840.0), vec2(pp.x, 880.0)];
                    e.path = Some(Path::new(&ctrl));
                    e.d = 300.0_f32.min(0.0);
                    e.st = St::Dive;
                    e.speed = 300.0;
                    e.shots = 2;
                }
            }
        }
        if taken {
            self.fx.popup(pp - vec2(0.0, 60.0), "SHIP CAPTURED".into(), RED);
            self.fx.ring(pp, RED, 200.0, 0.5);
            self.sfx.play(&self.sfx.warp, 0.6);
            self.player.alive = false;
            self.player.respawn = 2.6;
            self.player.weapon = Weapon::Single;
            self.lives -= 1;
            self.wings.clear();
            self.eshots.clear();
        }
    }

    // ───────────────────────── bosses ─────────────────────────

    pub(super) fn setup_boss(&mut self) {
        let d = self.d();
        let cycle = ((self.stage - 1) / 7) as i32;
        let kind = [BossKind::Queen, BossKind::Leviathan, BossKind::Citadel][cycle as usize % 3];
        let hp = match kind {
            BossKind::Queen => 84.0,
            BossKind::Leviathan => 92.0,
            BossKind::Citadel => 78.0,
        } + d * 3.0;
        let hp = hp as i32;
        let (plates, pods, pos) = match kind {
            BossKind::Queen => (vec![3 + cycle; 10], vec![12 + cycle * 2; 2], vec2(300.0, -170.0)),
            BossKind::Leviathan => (vec![5 + cycle; 12], vec![], vec2(300.0, -80.0)),
            BossKind::Citadel => (vec![], vec![11 + cycle; 4], vec2(300.0, -170.0)),
        };
        self.boss = Some(Boss {
            kind,
            rift: false,
            face: 0.0,
            segs: (0..plates.len()).map(|i| vec2(300.0, -120.0 - i as f32 * 36.0)).collect(),
            lunge: -7.0,
            aim: Vec2::ZERO,
            beam: -3.0,
            pair: 0,
            open: 0.0,
            pos,
            hp,
            max_hp: hp,
            t: 0.0,
            plates,
            pods,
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

    fn volley(&mut self, p: Vec2, v: Vec2) {
        if self.eshots.len() < 90 {
            self.eshots.push(EShot { pos: p, vel: v, orbit: false, big: true });
        }
    }

    /// Everything but the Queen's classic phase.
    pub(super) fn boss_special(&mut self, dt: f32) {
        let Some(mut b) = self.boss.take() else { return };
        let d = self.d();
        let fm = self.settings.fire_mul();
        let pp = self.player.pos;
        let alive = self.player.alive;
        let reach = (self.arena - 60.0).max(200.0);
        match b.kind {
            BossKind::Queen => {
                // she prowls the whole arena and floods it with her brood
                let goal = vec2(300.0 + (b.t * 0.42).sin() * reach * 0.6, 360.0 + (b.t * 0.61).cos() * 170.0);
                b.pos = b.pos.lerp(goal, 1.0 - (-dt * 1.4).exp());
                let want = art::angle_down((pp - b.pos).normalize_or_zero());
                b.face += wrap(want - b.face) * (1.0 - (-dt * 0.9).exp());
                b.burst_t -= dt;
                if b.burst_t <= 0.0 && alive {
                    b.burst_t = 2.7 / fm;
                    let gap = gen_range(0.0, TAU);
                    for i in 0..20 {
                        let a = gap + 0.55 + (TAU - 1.1) * i as f32 / 19.0;
                        self.volley(b.core(), turn(vec2(165.0 + d * 2.0, 0.0), a));
                    }
                    self.sfx.play(&self.sfx.eshoot, 0.4);
                }
                b.spawn_t -= dt;
                if b.spawn_t <= 0.0 && self.enemies.len() < 16 {
                    b.spawn_t = 3.4;
                    for i in 0..5 {
                        let kind = if i == 4 { Kind::Stinger } else { Kind::Drone };
                        let o = turn(vec2(110.0, 0.0), i as f32 * TAU / 5.0 + b.t);
                        self.hunter(kind, b.pos + o, 0.6);
                    }
                }
            }
            BossKind::Leviathan => {
                let was = b.pos;
                let haste = 1.0 + (12 - b.plates.len().min(12)) as f32 * 0.045;
                b.lunge += dt;
                let head = turn(vec2(0.0, 1.0), b.face);
                if b.rift {
                    // hunts: swims at the ship, but cannot turn sharply
                    let want = (pp + turn(vec2(0.0, 1.0), b.t * 1.7) * 60.0 - b.pos).normalize_or_zero();
                    let err = wrap(art::angle_down(want) - b.face);
                    b.face += err.clamp(-1.75 * dt, 1.75 * dt) * haste.min(1.3);
                    let weave = (b.t * 3.1).sin() * 0.5;
                    b.pos += turn(vec2(0.0, 1.0), b.face + weave) * 205.0 * haste * dt;
                    b.pos.x = b.pos.x.clamp(300.0 - reach - 40.0, 300.0 + reach + 40.0);
                    b.pos.y = b.pos.y.clamp(20.0, H - 20.0);
                } else {
                    let s = b.t * haste;
                    let mut goal = vec2(300.0 + (s * 0.83).sin() * 212.0, 235.0 + (s * 1.51).sin() * 96.0);
                    if b.lunge > 0.0 {
                        // rears back, marks its target, then strikes down the screen
                        if b.aim == Vec2::ZERO {
                            b.aim = vec2(pp.x.clamp(60.0, W - 60.0), 690.0);
                            self.sfx.play(&self.sfx.dive, 0.8);
                        }
                        let k = b.lunge;
                        goal = if k < 0.85 { vec2(b.aim.x, 165.0) } else if k < 1.7 { b.aim } else { goal };
                        if k > 1.7 {
                            b.lunge = -(6.2 - d * 0.06).max(4.0);
                            b.aim = Vec2::ZERO;
                        }
                    }
                    let rate = if b.lunge > 0.85 { 5.2 } else { 3.4 };
                    b.pos = b.pos.lerp(goal, 1.0 - (-dt * rate).exp());
                    let v = (b.pos - was) / dt;
                    if v.length() > 30.0 {
                        b.face += wrap(art::angle_down(v.normalize()) - b.face) * (1.0 - (-dt * 7.0).exp());
                    }
                }
                let mut prev = b.pos - head * 12.0;
                for s in b.segs.iter_mut() {
                    let r = *s - prev;
                    if r.length() > 35.0 {
                        *s = prev + r.normalize() * 35.0;
                    }
                    prev = *s;
                }
                b.burst_t -= dt;
                if b.burst_t <= 0.0 && alive && b.lunge < 0.0 {
                    b.burst_t = (if b.rift { 1.7 } else { 2.0 } - (d * 0.03).min(0.5)) / fm;
                    let m = b.core();
                    let base = aim(m, pp, 235.0 + d * 4.0, 0.0);
                    for i in -2..=2 {
                        self.volley(m, turn(base, i as f32 * 0.17));
                    }
                    self.sfx.play(&self.sfx.eshoot, 0.4);
                }
                // a ripple of shots runs down its body
                b.pod_t -= dt;
                if b.pod_t <= 0.0 && alive && !b.segs.is_empty() {
                    b.pod_t = 0.42 / fm;
                    b.pair = (b.pair + 1) % b.segs.len();
                    let s = b.segs[b.pair];
                    if s.y > 0.0 && s.distance(pp) > 90.0 {
                        let v = if b.rift { aim(s, pp, 150.0, 0.5) } else { vec2(0.0, 195.0 + d * 4.0) };
                        self.volley(s, v);
                    }
                }
            }
            BossKind::Citadel => {
                let guns = b.pods.iter().any(|&p| p > 0);
                if b.rift {
                    b.pos = b.pos.lerp(vec2(300.0, 400.0), 1.0 - (-dt * 1.3).exp());
                    // it turns to follow, slowly enough to be out-flown
                    let want = art::angle_down((pp - b.pos).normalize_or_zero());
                    b.face += wrap(want - b.face).clamp(-0.62 * dt, 0.62 * dt);
                } else {
                    b.pos = b.pos.lerp(vec2(300.0 + (b.t * 0.5).sin() * 62.0, 176.0 + (b.t * 0.8).sin() * 10.0), 1.0 - (-dt * 2.0).exp());
                }
                let open = b.rift || !guns || (b.t % 6.5) > 3.0;
                b.open += ((open as i32 as f32) - b.open) * (1.0 - (-dt * 5.0).exp());
                b.beam += dt;
                if b.beam > BEAM_END {
                    b.beam = -(if b.rift { 1.3 } else { 2.2 });
                    b.pair = 1 - b.pair;
                }
                if b.beam > 0.0 && b.beam - dt <= 0.0 {
                    self.sfx.play(&self.sfx.warp, 0.35);
                }
                if b.beam > BEAM_WARN && b.beam - dt <= BEAM_WARN {
                    self.sfx.play(&self.sfx.big_boom, 0.6);
                    self.fx.shake = self.fx.shake.max(6.0);
                }
                b.pod_t -= dt;
                if b.pod_t <= 0.0 && alive {
                    b.pod_t = (0.62 - (d * 0.01).min(0.2)) / fm;
                    b.spiral_t += 1.0;
                    let i = b.spiral_t as usize % b.pods.len();
                    if b.pods[i] > 0 {
                        let m = b.pod_pos(i);
                        let v = aim(m, pp, 250.0 + d * 4.0, 0.03);
                        self.volley(m + v.normalize_or_zero() * 26.0, v);
                        self.sfx.play(&self.sfx.eshoot, 0.3);
                    }
                }
                b.burst_t -= dt;
                if b.burst_t <= 0.0 && alive && b.open > 0.6 {
                    b.burst_t = 2.1 / fm;
                    let f = turn(vec2(0.0, 1.0), b.face);
                    for i in -4..=4 {
                        self.volley(b.core(), turn(f, i as f32 * 0.21 + 0.1) * 190.0);
                    }
                }
                b.spawn_t -= dt;
                if b.rift && b.spawn_t <= 0.0 && self.enemies.len() < 9 {
                    b.spawn_t = 5.0;
                    for _ in 0..3 {
                        let p = self.edge();
                        self.hunter(Kind::Drone, p, 0.8);
                    }
                }
            }
        }
        self.boss = Some(b);
    }

    /// Half health: the boss tears the grid and the fight changes shape.
    pub(super) fn boss_rift(&mut self) {
        let Some(b) = self.boss.as_mut() else { return };
        b.rift = true;
        // free flight fires several times faster, so the second half is built to take it
        b.hp *= 8;
        b.max_hp *= 8;
        b.shown *= 8.0;
        b.hint = 3.0;
        b.beam = -2.5;
        b.lunge = -99.0;
        b.burst_t = 2.2;
        b.spawn_t = 2.0;
        for p in b.plates.iter_mut() {
            if b.kind == BossKind::Queen {
                *p = 0;
            }
        }
        let c = b.pos;
        for e in &mut self.enemies {
            e.dead = true;
        }
        self.open_free();
        self.fx.explode(c, WHITE, 2.4);
        self.grid.punch(c, 1100.0, 380.0);
    }
}
