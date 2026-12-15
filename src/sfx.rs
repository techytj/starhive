//! STARHIVE audio engine.
//!
//! Every sound and all three music tracks are synthesised at start-up (on
//! background threads) at 44.1 kHz stereo: band-limited oscillators, FM,
//! zero-delay-feedback resonant filters, a Freeverb-style stereo reverb,
//! ping-pong delay, kick side-chain, saturation and peak mastering.

use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound};
use std::f32::consts::{PI, TAU};

pub const SR: f32 = 44100.0;
type Buf = Vec<[f32; 2]>;

fn ns(sec: f32) -> usize {
    (sec * SR) as usize
}
fn mtof(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}

// ───────────────────────── DSP building blocks ─────────────────────────

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Default)]
struct Saw(f32);
impl Saw {
    fn next(&mut self, f: f32) -> f32 {
        let dt = (f / SR).min(0.5);
        let t = self.0;
        self.0 = (self.0 + dt).fract();
        2.0 * t - 1.0 - blep(t, dt)
    }
}

#[derive(Clone, Copy, Default)]
struct Sqr(f32);
impl Sqr {
    fn next(&mut self, f: f32, duty: f32) -> f32 {
        let dt = (f / SR).min(0.5);
        let t = self.0;
        self.0 = (self.0 + dt).fract();
        let mut v = if t < duty { 1.0 } else { -1.0 };
        v += blep(t, dt);
        v -= blep((t - duty).rem_euclid(1.0), dt);
        v
    }
}

#[derive(Clone, Copy, Default)]
struct Sine(f32);
impl Sine {
    fn next(&mut self, f: f32) -> f32 {
        let v = (self.0 * TAU).sin();
        self.0 = (self.0 + f / SR).fract();
        v
    }
    fn pm(&mut self, f: f32, pm: f32) -> f32 {
        let v = (self.0 * TAU + pm).sin();
        self.0 = (self.0 + f / SR).fract();
        v
    }
}

/// Zero-delay-feedback state-variable filter (Zavalishin TPT).
#[derive(Clone, Copy, Default)]
struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    fn run(&mut self, x: f32, fc: f32, q: f32) -> (f32, f32, f32) {
        let g = (PI * fc.clamp(20.0, SR * 0.45) / SR).tan();
        let k = 1.0 / q.max(0.3);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.b;
        let v1 = a1 * self.a + a2 * v3;
        let v2 = self.b + a2 * self.a + a3 * v3;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        (v2, v1, x - k * v1 - v2)
    }
    fn lp(&mut self, x: f32, fc: f32, q: f32) -> f32 {
        self.run(x, fc, q).0
    }
    fn bp(&mut self, x: f32, fc: f32, q: f32) -> f32 {
        self.run(x, fc, q).1
    }
    fn hp(&mut self, x: f32, fc: f32, q: f32) -> f32 {
        self.run(x, fc, q).2
    }
}

fn env(t: f32, a: f32, d: f32) -> f32 {
    if t < a {
        t / a
    } else {
        (-(t - a) / d).exp()
    }
}

/// Attack/hold/release gate for sustained notes.
fn gate(t: f32, len: f32, a: f32, r: f32) -> f32 {
    let up = (t / a).min(1.0);
    let down = if t > len { (1.0 - (t - len) / r).max(0.0) } else { 1.0 };
    up * down
}

fn pan(x: f32, p: f32) -> [f32; 2] {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    [x * a.cos() * 1.414, x * a.sin() * 1.414]
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}
impl Comb {
    fn run(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.store = y * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * fb;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}
struct Allpass {
    buf: Vec<f32>,
    i: usize,
}
impl Allpass {
    fn run(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let y = -x + b;
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}

/// Freeverb-style stereo reverb.
struct Reverb {
    c: [Vec<Comb>; 2],
    a: [Vec<Allpass>; 2],
    fb: f32,
    damp: f32,
}
impl Reverb {
    fn new(room: f32, damp: f32) -> Reverb {
        let combs = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        let aps = [556, 441, 341, 225];
        let mk = |spread: usize| {
            (
                combs.iter().map(|&n| Comb { buf: vec![0.0; n + spread], i: 0, store: 0.0 }).collect::<Vec<_>>(),
                aps.iter().map(|&n| Allpass { buf: vec![0.0; n + spread], i: 0 }).collect::<Vec<_>>(),
            )
        };
        let (cl, al) = mk(0);
        let (cr, ar) = mk(23);
        Reverb { c: [cl, cr], a: [al, ar], fb: 0.7 + room * 0.28, damp }
    }
    fn run(&mut self, x: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        for ch in 0..2 {
            let mut s = 0.0;
            for c in &mut self.c[ch] {
                s += c.run(x * 0.015, self.fb, self.damp);
            }
            for a in &mut self.a[ch] {
                s = a.run(s);
            }
            out[ch] = s;
        }
        out
    }
}

fn render(dur: f32, mut f: impl FnMut(f32) -> [f32; 2]) -> Buf {
    (0..ns(dur)).map(|i| f(i as f32 / SR)).collect()
}

fn add_reverb(b: &mut Buf, wet: f32, room: f32, damp: f32, tail: f32) {
    let mut r = Reverb::new(room, damp);
    b.extend(std::iter::repeat([0.0, 0.0]).take(ns(tail)));
    for s in b.iter_mut() {
        let w = r.run((s[0] + s[1]) * 0.5);
        s[0] += w[0] * wet;
        s[1] += w[1] * wet;
    }
}

/// Ping-pong delay; returns only the wet signal (same length as input + tail).
fn delay_wet(b: &Buf, time: f32, fb: f32, tail: f32) -> Buf {
    let d = ns(time).max(1);
    let n = b.len() + ns(tail);
    let mut l = vec![0.0; d];
    let mut r = vec![0.0; d];
    let mut lp = [Svf::default(), Svf::default()];
    let mut out = vec![[0.0f32; 2]; n];
    for i in 0..n {
        let x = b.get(i).copied().unwrap_or([0.0, 0.0]);
        let k = i % d;
        let (dl, dr) = (l[k], r[k]);
        l[k] = lp[0].lp((x[0] + x[1]) * 0.5 + dr * fb, 5000.0, 0.7);
        r[k] = lp[1].lp(dl * fb, 5000.0, 0.7);
        out[i] = [dl, dr];
    }
    out
}

fn add_delay(b: &mut Buf, time: f32, fb: f32, wet: f32, tail: f32) {
    let w = delay_wet(b, time, fb, tail);
    b.resize(w.len(), [0.0, 0.0]);
    for (s, x) in b.iter_mut().zip(w.iter()) {
        s[0] += x[0] * wet;
        s[1] += x[1] * wet;
    }
}

/// Soft-clip and normalise to `peak`, then trim trailing silence.
fn master(mut b: Buf, peak: f32, drive: f32) -> Buf {
    for s in b.iter_mut() {
        s[0] = (s[0] * drive).tanh();
        s[1] = (s[1] * drive).tanh();
    }
    let m = b.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
    if m > 0.0 {
        let g = peak / m;
        for s in b.iter_mut() {
            s[0] *= g;
            s[1] *= g;
        }
    }
    while b.len() > 1000 && b.last().map(|s| s[0].abs().max(s[1].abs()) < 1e-4).unwrap_or(false) {
        b.pop();
    }
    let n = b.len();
    let f = ns(0.005).min(n);
    for i in 0..f {
        let g = i as f32 / f as f32;
        b[n - 1 - i][0] *= g;
        b[n - 1 - i][1] *= g;
    }
    b
}

fn mix_into(dst: &mut Buf, src: &Buf, at: usize, gain: f32) {
    if dst.len() < at + src.len() {
        dst.resize(at + src.len(), [0.0, 0.0]);
    }
    for (i, s) in src.iter().enumerate() {
        dst[at + i][0] += s[0] * gain;
        dst[at + i][1] += s[1] * gain;
    }
}

fn wav(b: &Buf) -> Vec<u8> {
    let data_len = (b.len() * 4) as u32;
    let mut o = Vec::with_capacity(44 + data_len as usize);
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + data_len).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&(SR as u32).to_le_bytes());
    o.extend_from_slice(&(SR as u32 * 4).to_le_bytes());
    o.extend_from_slice(&4u16.to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&data_len.to_le_bytes());
    let mut dither = Rng(99);
    for s in b {
        for &x in s {
            let v = (x.clamp(-1.0, 1.0) * 32000.0 + dither.f() * 0.5) as i16;
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    o
}

// ───────────────────────── sound effects ─────────────────────────

fn sfx_shoot() -> Buf {
    let (mut c, mut m, mut sub) = (Sine::default(), Sine::default(), Sine::default());
    let mut n = Rng(1);
    let mut hp = Svf::default();
    let mut b = render(0.16, |t| {
        let f = 420.0 + 2300.0 * (-t * 38.0).exp();
        let idx = 2.6 * (-t * 28.0).exp();
        let zap = c.pm(f, idx * m.next(f * 1.5)) * env(t, 0.0008, 0.05);
        let click = hp.hp(n.f(), 3000.0, 0.7) * (-t * 700.0).exp() * 0.5;
        let thump = sub.next(170.0 * (-t * 25.0).exp() + 60.0) * (-t * 45.0).exp() * 0.45;
        let s = zap * 0.8 + click + thump;
        [s * 0.92, s]
    });
    add_delay(&mut b, 0.045, 0.25, 0.22, 0.12);
    add_reverb(&mut b, 0.12, 0.4, 0.4, 0.25);
    master(b, 0.85, 1.6)
}

fn sfx_eshoot() -> Buf {
    let (mut a, mut a2) = (Saw::default(), Saw::default());
    let mut f1 = Svf::default();
    let mut b = render(0.26, |t| {
        let wob = 1.0 + (t * 70.0).sin() * 0.04;
        let f = (760.0 - t * 1900.0).max(180.0) * wob;
        let x = a.next(f) + a2.next(f * 1.01);
        let y = f1.lp(x, 600.0 + 4200.0 * (-t * 14.0).exp(), 4.0) * env(t, 0.002, 0.08);
        pan(y, 0.15 * (t * 30.0).sin())
    });
    add_reverb(&mut b, 0.2, 0.5, 0.3, 0.3);
    master(b, 0.8, 1.4)
}

fn sfx_hit() -> Buf {
    let (mut c, mut m) = (Sine::default(), Sine::default());
    let mut n = Rng(4);
    let mut hp = Svf::default();
    let mut b = render(0.22, |t| {
        let bell = c.pm(2350.0, 2.2 * (-t * 25.0).exp() * m.next(2350.0 * 3.47)) * env(t, 0.0005, 0.04);
        let tick = hp.hp(n.f(), 6000.0, 0.7) * (-t * 900.0).exp();
        let s = bell * 0.7 + tick * 0.5;
        [s, s * 0.9]
    });
    add_reverb(&mut b, 0.18, 0.45, 0.2, 0.3);
    master(b, 0.75, 1.2)
}

fn explosion(len: f32, sub_hz: f32, bright: f32, seed: u32, debris: f32) -> Buf {
    let (mut nl, mut nr) = (Rng(seed), Rng(seed.wrapping_mul(7) + 3));
    let (mut fl, mut fr, mut hpf) = (Svf::default(), Svf::default(), Svf::default());
    let mut rum = Svf::default();
    let mut sub = Sine::default();
    let mut dn = Rng(seed + 11);
    let mut crackle = 0.0f32;
    let mut b = render(len, |t| {
        let k = (-t / (len * 0.22)).exp();
        let fc = 180.0 + bright * 7000.0 * (-t * 7.0).exp();
        let (wl, wr) = (nl.f(), nr.f());
        let body_l = fl.lp(wl, fc, 0.9);
        let body_r = fr.lp(wr, fc * 1.07, 0.9);
        let crack = hpf.hp(wl, 2500.0, 0.7) * (-t * 160.0).exp() * 0.9;
        let rumble = rum.lp(wl + wr, 140.0, 1.1) * (-t / (len * 0.45)).exp() * 1.2;
        let s = sub.next(sub_hz * (1.0 + 1.6 * (-t * 16.0).exp())) * (-t / (len * 0.3)).exp() * 1.1;
        if dn.f() > 1.0 - debris * 0.004 * (1.0 - t / len) {
            crackle = 1.0;
        }
        crackle *= 0.93;
        let deb = crackle * dn.f() * 0.6;
        let l = (body_l * k * 1.5 + crack + rumble + s + deb).tanh();
        let r = (body_r * k * 1.5 + crack + rumble + s - deb).tanh();
        [l, r]
    });
    add_reverb(&mut b, 0.35, 0.75, 0.35, len * 0.6);
    master(b, 0.95, 1.3)
}

fn sfx_die() -> Buf {
    let mut a = Saw::default();
    let mut f1 = Svf::default();
    let mut zap = render(1.0, |t| {
        let f = 1400.0 * (-t * 3.0).exp() + 40.0;
        let g = if ((t * 22.0) as i32) % 3 == 0 { 0.3 } else { 1.0 };
        let x = f1.lp(a.next(f), 2500.0 * (-t * 2.0).exp() + 200.0, 3.0);
        let x = (x * 6.0).round() / 6.0 * g * env(t, 0.002, 0.35);
        pan(x, (t * 9.0).sin() * 0.6)
    });
    let boom = explosion(2.0, 55.0, 0.9, 77, 1.0);
    mix_into(&mut zap, &boom, ns(0.05), 1.0);
    master(zap, 0.95, 1.2)
}

fn sfx_dive() -> Buf {
    let (mut s, mut s2) = (Sine::default(), Sine::default());
    let mut n = Rng(8);
    let mut air = Svf::default();
    let mut b = render(1.0, |t| {
        let p = t;
        let vib = 1.0 + (t * 34.0).sin() * 0.018;
        let f = (1700.0 - p * 1200.0) * vib;
        let tone = s.next(f) * 0.6 + s2.next(f * 2.0) * 0.12;
        let wind = air.bp(n.f(), f * 0.9, 6.0) * 0.5;
        let a = (p * 12.0).min(1.0) * (1.0 - p).max(0.0).powf(1.3);
        pan((tone + wind) * a, -0.8 + p * 1.6)
    });
    add_reverb(&mut b, 0.25, 0.6, 0.3, 0.6);
    master(b, 0.8, 1.2)
}

fn bell(f: f32, len: f32, bright: f32) -> Buf {
    let (mut c, mut m, mut c2) = (Sine::default(), Sine::default(), Sine::default());
    render(len, |t| {
        let i = bright * (-t * 6.0).exp();
        let s = c.pm(f, i * m.next(f * 3.5)) * env(t, 0.002, len * 0.35) + c2.next(f * 2.001) * env(t, 0.001, len * 0.12) * 0.25;
        [s, s]
    })
}

fn arpeggio(notes: &[f32], step: f32, len: f32, bright: f32) -> Buf {
    let mut b: Buf = vec![];
    for (i, &m) in notes.iter().enumerate() {
        let mut nb = bell(mtof(m), len, bright);
        let p = if i % 2 == 0 { -0.45 } else { 0.45 };
        for s in nb.iter_mut() {
            let x = s[0];
            *s = pan(x, p);
        }
        mix_into(&mut b, &nb, ns(step * i as f32), 0.5);
    }
    b
}

fn supersaw_chord(notes: &[f32], len: f32, open: f32) -> Buf {
    let mut oscs: Vec<(Saw, f32, f32)> = vec![];
    for &m in notes {
        for (k, det) in [-0.12f32, -0.05, 0.0, 0.05, 0.12].iter().enumerate() {
            oscs.push((Saw(k as f32 * 0.13), mtof(m + det), -0.9 + k as f32 * 0.45));
        }
    }
    let (mut fl, mut fr) = (Svf::default(), Svf::default());
    render(len, |t| {
        let mut l = 0.0;
        let mut r = 0.0;
        for (o, f, p) in oscs.iter_mut() {
            let v = o.next(*f);
            l += v * (1.0 - *p) * 0.5;
            r += v * (1.0 + *p) * 0.5;
        }
        let fc = 600.0 + open * 6000.0 * (1.0 - (-t * 5.0).exp());
        let g = gate(t, len - 0.3, 0.01, 0.3) * 0.08;
        [fl.lp(l, fc, 1.0) * g, fr.lp(r, fc, 1.0) * g]
    })
}

fn sfx_power() -> Buf {
    let mut b = arpeggio(&[72.0, 76.0, 79.0, 84.0, 88.0, 91.0, 96.0], 0.045, 0.5, 2.0);
    let mut n = Rng(5);
    let mut f1 = Svf::default();
    let sweep = render(0.5, |t| {
        let x = f1.bp(n.f(), 800.0 + t * 14000.0, 3.0) * (t / 0.5) * (1.0 - t / 0.5) * 1.2;
        [x, x]
    });
    mix_into(&mut b, &sweep, 0, 0.6);
    add_delay(&mut b, 0.11, 0.35, 0.35, 0.4);
    add_reverb(&mut b, 0.35, 0.7, 0.2, 0.8);
    master(b, 0.85, 1.1)
}

fn sfx_life() -> Buf {
    let mut b = supersaw_chord(&[67.0, 71.0, 74.0, 79.0], 1.4, 1.0);
    let bells = arpeggio(&[79.0, 83.0, 86.0, 91.0, 86.0, 91.0, 95.0], 0.07, 0.7, 2.5);
    mix_into(&mut b, &bells, 0, 1.4);
    add_delay(&mut b, 0.14, 0.3, 0.3, 0.4);
    add_reverb(&mut b, 0.45, 0.8, 0.25, 1.2);
    master(b, 0.9, 1.1)
}

fn sfx_clear() -> Buf {
    let mut b = arpeggio(&[67.0, 72.0, 76.0, 79.0, 76.0, 79.0, 84.0], 0.09, 0.8, 1.8);
    let pad = supersaw_chord(&[60.0, 64.0, 67.0, 72.0], 1.6, 0.6);
    mix_into(&mut b, &pad, ns(0.5), 1.2);
    add_delay(&mut b, 0.18, 0.3, 0.25, 0.4);
    add_reverb(&mut b, 0.45, 0.8, 0.25, 1.2);
    master(b, 0.88, 1.1)
}

fn sfx_blip() -> Buf {
    let mut b = arpeggio(&[81.0, 88.0], 0.035, 0.18, 1.0);
    add_reverb(&mut b, 0.15, 0.4, 0.3, 0.2);
    master(b, 0.7, 1.0)
}

fn sfx_steps() -> Vec<Buf> {
    [45.0, 44.0, 43.0, 42.0]
        .iter()
        .map(|&m| {
            let f = mtof(m - 12.0);
            let (mut a, mut sub) = (Saw::default(), Sine::default());
            let mut lp = Svf::default();
            let mut n = Rng(3);
            let b = render(0.32, |t| {
                let x = lp.lp(a.next(f), 120.0 + 1400.0 * (-t * 30.0).exp(), 2.0);
                let s = sub.next(f) * 0.9;
                let click = n.f() * (-t * 1500.0).exp() * 0.25;
                let y = ((x * 0.7 + s) * env(t, 0.002, 0.09) + click).tanh();
                [y, y]
            });
            master(b, 0.85, 1.4)
        })
        .collect()
}

fn sfx_ufo() -> Buf {
    // seamless 0.5 s loop: every modulator completes whole cycles
    let (mut c, mut m) = (Sine::default(), Sine::default());
    let mut f1 = Svf::default();
    let b = render(0.5, |t| {
        let lfo = (t * TAU * 8.0).sin();
        let f = 720.0 + lfo * 180.0;
        let ring = c.pm(f, 1.2 * m.next(f * 0.5)) * 0.6;
        let y = f1.lp(ring, 3000.0, 1.5);
        pan(y, (t * TAU * 2.0).sin() * 0.5)
    });
    let mut b = b;
    for s in b.iter_mut() {
        s[0] = (s[0] * 1.2).tanh() * 0.6;
        s[1] = (s[1] * 1.2).tanh() * 0.6;
    }
    b
}

fn sfx_start() -> Buf {
    let mut b: Buf = vec![];
    let stabs: [(&[f32], f32); 4] = [
        (&[57.0, 60.0, 64.0], 0.0),
        (&[53.0, 57.0, 60.0], 0.35),
        (&[55.0, 60.0, 64.0], 0.7),
        (&[55.0, 59.0, 62.0, 67.0], 1.05),
    ];
    for (ch, at) in stabs {
        let s = supersaw_chord(ch, if at > 1.0 { 1.4 } else { 0.32 }, 1.0);
        mix_into(&mut b, &s, ns(at), 1.0);
    }
    let mel = arpeggio(&[76.0, 79.0, 81.0, 84.0, 83.0, 79.0, 86.0], 0.175, 0.5, 1.6);
    mix_into(&mut b, &mel, 0, 1.1);
    let kick = kick_voice(1.0);
    for at in [0.0, 0.35, 0.7, 1.05] {
        mix_into(&mut b, &kick, ns(at), 0.6);
    }
    add_delay(&mut b, 0.175, 0.3, 0.25, 0.4);
    add_reverb(&mut b, 0.4, 0.82, 0.3, 1.5);
    master(b, 0.9, 1.15)
}

fn sfx_warp() -> Buf {
    let mut oscs = [Saw(0.0), Saw(0.3), Saw(0.6), Saw(0.1), Saw(0.8)];
    let mut n = Rng(21);
    let (mut fl, mut fr, mut nf) = (Svf::default(), Svf::default(), Svf::default());
    let mut b = render(2.6, |t| {
        let p = (t / 2.2).min(1.0);
        let base = 70.0 * 2f32.powf(p * p * 3.0);
        let mut l = 0.0;
        let mut r = 0.0;
        for (k, o) in oscs.iter_mut().enumerate() {
            let v = o.next(base * (1.0 + (k as f32 - 2.0) * 0.012));
            l += v * (1.0 - k as f32 * 0.25);
            r += v * (k as f32 * 0.25);
        }
        let fc = 200.0 + p * p * 9000.0;
        let noise = nf.bp(n.f(), fc * 0.7, 2.0) * 0.8;
        let a = (t * 3.0).min(1.0) * if t > 2.2 { (1.0 - (t - 2.2) / 0.4).max(0.0) } else { 1.0 };
        [(fl.lp(l, fc, 2.5) * 0.25 + noise) * a, (fr.lp(r, fc, 2.5) * 0.25 + noise) * a]
    });
    let hit = explosion(1.2, 45.0, 0.6, 31, 0.0);
    mix_into(&mut b, &hit, ns(2.15), 0.7);
    add_reverb(&mut b, 0.3, 0.8, 0.3, 1.0);
    master(b, 0.92, 1.2)
}

fn sfx_nova() -> Buf {
    let mut n = Rng(41);
    let mut f1 = Svf::default();
    let mut b = render(0.35, |t| {
        let p = t / 0.35;
        let x = f1.bp(n.f(), 300.0 + p * 6000.0, 1.5) * p * p * 1.5;
        [x, -x]
    });
    let boom = explosion(2.4, 38.0, 1.0, 43, 0.5);
    mix_into(&mut b, &boom, ns(0.33), 1.0);
    let shimmer = arpeggio(&[84.0, 91.0, 96.0, 100.0, 103.0], 0.02, 1.5, 3.0);
    mix_into(&mut b, &shimmer, ns(0.35), 0.8);
    add_reverb(&mut b, 0.35, 0.9, 0.3, 1.5);
    master(b, 0.95, 1.2)
}

// ───────────────────────── music ─────────────────────────

fn kick_voice(vel: f32) -> Buf {
    let mut s = Sine::default();
    let mut n = Rng(13);
    render(0.42, |t| {
        let f = 46.0 + 120.0 * (-t * 30.0).exp();
        let x = s.next(f) * (-t * 7.0).exp() + n.f() * (-t * 700.0).exp() * 0.25;
        let y = (x * 1.8).tanh() * vel;
        [y, y]
    })
}

fn snare_voice(vel: f32, seed: u32) -> Buf {
    let mut s = Sine::default();
    let mut n = Rng(seed);
    let (mut bp, mut hp) = (Svf::default(), Svf::default());
    render(0.3, |t| {
        let w = n.f();
        let tone = s.next(185.0 + 40.0 * (-t * 40.0).exp()) * (-t * 28.0).exp() * 0.55;
        let body = bp.bp(w, 1900.0, 0.7) * (-t * 13.0).exp();
        let sizzle = hp.hp(w, 6000.0, 0.7) * (-t * 22.0).exp() * 0.45;
        let y = ((tone + body + sizzle) * 1.3).tanh() * vel;
        [y, y]
    })
}

fn hat_voice(vel: f32, open: bool, seed: u32) -> Buf {
    let mut n = Rng(seed);
    let mut hp = Svf::default();
    let d = if open { 0.09 } else { 0.022 };
    render(if open { 0.35 } else { 0.08 }, |t| {
        let y = hp.hp(n.f(), 8000.0, 0.9) * (-t / d).exp() * vel;
        pan(y, 0.25)
    })
}

struct Bar {
    root: i32,
    ch: [i32; 3],
    drums: u8, // 0 none, 1 kick+hats, 2 full, 3 full + driving fills
    bass: bool,
    pad: bool,
    arp: bool,
    lead: Vec<(u32, i32, u32)>,
}

struct Song {
    bpm: f32,
    bars: Vec<Bar>,
    bass_8ths: bool,
    bright: f32,
    lead_vol: f32,
}

fn chord(name: &str) -> (i32, [i32; 3]) {
    match name {
        "Am" => (45, [57, 60, 64]),
        "F" => (41, [53, 57, 60]),
        "C" => (48, [55, 60, 64]),
        "G" => (43, [55, 59, 62]),
        "Em" => (40, [55, 59, 64]),
        "Dm" => (38, [50, 53, 57]),
        "Bb" => (46, [53, 58, 62]),
        "Gm" => (43, [55, 58, 62]),
        "A" => (45, [52, 57, 61]),
        _ => (45, [57, 60, 64]),
    }
}

fn render_song(song: &Song) -> Buf {
    let step = 60.0 / song.bpm / 4.0;
    let total = ns(step * 16.0 * song.bars.len() as f32);
    let tail = ns(3.0);
    let len = total + tail;
    let z = || vec![[0.0f32, 0.0]; len];
    let (mut drums, mut sc, mut arp, mut lead) = (z(), z(), z(), z());
    let mut rev_send = z();
    let mut dly_send = z();
    let mut kicks: Vec<usize> = vec![];
    let kick = kick_voice(1.0);
    let snares: Vec<Buf> = (0..4).map(|i| snare_voice(1.0, 100 + i)).collect();
    let hats: Vec<Buf> = (0..4).map(|i| hat_voice(1.0, false, 200 + i)).collect();
    let ohat = hat_voice(1.0, true, 300);

    for (bi, bar) in song.bars.iter().enumerate() {
        let bar_at = |s: u32| ns(step * (bi as f32 * 16.0 + s as f32));
        for s in 0..16u32 {
            let at = bar_at(s);
            if bar.drums >= 1 {
                let k = s % 4 == 0 || (bar.drums == 3 && (s == 14 || (s == 7 && bi % 2 == 1)));
                if k {
                    mix_into(&mut drums, &kick, at, 0.95);
                    kicks.push(at);
                }
                let v = if s % 2 == 0 { 0.32 } else { 0.18 };
                mix_into(&mut drums, &hats[(s as usize + bi) % 4], at, v);
                if bar.drums >= 2 && s % 4 == 2 {
                    mix_into(&mut drums, &ohat, at, 0.22);
                }
            }
            if bar.drums >= 2 && (s == 4 || s == 12) {
                let sn = &snares[(bi + s as usize) % 4];
                mix_into(&mut drums, sn, at, 0.6);
                mix_into(&mut rev_send, sn, at, 0.5);
            }
        }
        if bar.bass {
            let f0 = mtof(bar.root as f32);
            let notes: Vec<(u32, f32, u32)> = if song.bass_8ths {
                (0..8).map(|i| (i * 2, if i % 2 == 1 { f0 * 2.0 } else { f0 }, 2)).collect()
            } else {
                (0..16).map(|i| (i, if i % 2 == 1 { f0 * 2.0 } else { f0 }, 1)).collect()
            };
            for (s, f, l) in notes {
                let (mut a, mut a2, mut sub) = (Saw::default(), Saw(0.5), Sine::default());
                let mut lp = Svf::default();
                let nl = step * l as f32;
                let b = render(nl + 0.03, |t| {
                    let x = a.next(f) * 0.6 + a2.next(f * 1.004) * 0.6;
                    let y = lp.lp(x, 160.0 + song.bright * 1800.0 * (-t * 16.0).exp(), 1.4);
                    let g = gate(t, nl - 0.01, 0.002, 0.03);
                    let o = (y + sub.next(f * 0.5) * 0.7) * g;
                    [o, o]
                });
                mix_into(&mut sc, &b, bar_at(s), 0.5);
            }
        }
        if bar.pad {
            let notes: Vec<f32> = bar.ch.iter().map(|&m| m as f32).chain([bar.root as f32 + 12.0]).collect();
            let p = supersaw_chord(&notes, step * 16.0 + 0.35, 0.35 * song.bright);
            mix_into(&mut sc, &p, bar_at(0), 0.85);
            mix_into(&mut rev_send, &p, bar_at(0), 0.35);
        }
        if bar.arp {
            for s in 0..16u32 {
                let m = bar.ch[(s as usize) % 3] + 12 + if s >= 8 { 12 } else { 0 };
                let f = mtof(m as f32);
                let mut o = Sqr::default();
                let mut lp = Svf::default();
                let b = render(step * 1.8, |t| {
                    let y = lp.lp(o.next(f, 0.25), 700.0 + 4500.0 * (-t * 18.0).exp(), 2.0) * (-t * 10.0).exp() * 0.35;
                    pan(y, if s % 2 == 0 { -0.55 } else { 0.55 })
                });
                mix_into(&mut arp, &b, bar_at(s), 1.0);
                mix_into(&mut dly_send, &b, bar_at(s), 0.6);
            }
        }
        for &(s, m, l) in &bar.lead {
            let f = mtof(m as f32);
            let nl = step * l as f32;
            let (mut a, mut a2, mut q) = (Saw::default(), Saw(0.37), Sqr::default());
            let mut lp = Svf::default();
            let b = render(nl + 0.15, |t| {
                let vib = 1.0 + ((t - 0.15).max(0.0) * TAU * 5.5).sin() * 0.006 * (t * 3.0).min(1.0);
                let ff = f * vib;
                let x = a.next(ff) + a2.next(ff * 1.005) + q.next(ff * 0.5, 0.5) * 0.4;
                let y = lp.lp(x, 1400.0 + 2200.0 * song.bright, 1.6) * gate(t, nl, 0.012, 0.12) * 0.32;
                [y, y]
            });
            mix_into(&mut lead, &b, bar_at(s), song.lead_vol);
            mix_into(&mut dly_send, &b, bar_at(s), 0.45 * song.lead_vol);
            mix_into(&mut rev_send, &b, bar_at(s), 0.35 * song.lead_vol);
        }
    }

    // kick side-chain on bass + pad
    kicks.sort_unstable();
    let mut ki = 0;
    let mut last: Option<usize> = None;
    for (i, s) in sc.iter_mut().enumerate() {
        while ki < kicks.len() && kicks[ki] <= i {
            last = Some(kicks[ki]);
            ki += 1;
        }
        let g = match last {
            Some(k) => 1.0 - 0.6 * (-((i - k) as f32 / SR) / 0.12).exp(),
            None => 1.0,
        };
        s[0] *= g;
        s[1] *= g;
    }

    let echo = delay_wet(&dly_send, step * 3.0, 0.42, 0.0);
    let mut rv = Reverb::new(0.88, 0.3);
    let mut out = vec![[0.0f32; 2]; len];
    for i in 0..len {
        let d = echo[i];
        let w = rv.run((rev_send[i][0] + rev_send[i][1]) * 0.5 + (d[0] + d[1]) * 0.15);
        for c in 0..2 {
            out[i][c] = drums[i][c] * 0.9 + sc[i][c] + arp[i][c] * 0.55 + lead[i][c] + d[c] * 0.35 + w[c] * 0.55;
        }
    }
    // wrap the tail to the start so the loop is seamless
    for i in 0..tail {
        out[i][0] += out[total + i][0];
        out[i][1] += out[total + i][1];
    }
    out.truncate(total);
    for s in out.iter_mut() {
        s[0] = (s[0] * 0.9).tanh();
        s[1] = (s[1] * 0.9).tanh();
    }
    let m = out.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
    let g = if m > 0.0 { 0.9 / m } else { 1.0 };
    for s in out.iter_mut() {
        s[0] *= g;
        s[1] *= g;
    }
    out
}

fn bar(name: &str, drums: u8, bass: bool, pad: bool, arp: bool, lead: &[(u32, i32, u32)]) -> Bar {
    let (root, ch) = chord(name);
    Bar { root, ch, drums, bass, pad, arp, lead: lead.to_vec() }
}

fn song_play() -> Song {
    let a = ["Am", "F", "C", "G"];
    let b = ["F", "G", "Am", "Em", "F", "G", "C", "G"];
    let lead_b: [&[(u32, i32, u32)]; 8] = [
        &[(0, 72, 6), (6, 74, 2), (8, 76, 8)],
        &[(0, 74, 4), (4, 71, 4), (8, 67, 8)],
        &[(0, 72, 4), (4, 76, 4), (8, 81, 8)],
        &[(0, 79, 6), (6, 76, 2), (8, 71, 8)],
        &[(0, 77, 4), (4, 76, 4), (8, 72, 8)],
        &[(0, 74, 4), (4, 79, 4), (8, 83, 8)],
        &[(0, 84, 8), (8, 79, 8)],
        &[(0, 83, 4), (4, 81, 4), (8, 79, 8)],
    ];
    let lead_a: [&[(u32, i32, u32)]; 8] = [
        &[(0, 76, 4), (4, 72, 4), (8, 69, 4), (12, 72, 4)],
        &[(0, 77, 8), (8, 76, 4), (12, 72, 4)],
        &[(0, 79, 4), (4, 76, 4), (8, 72, 8)],
        &[(0, 74, 8), (8, 71, 8)],
        &[(0, 81, 6), (6, 79, 2), (8, 76, 8)],
        &[(0, 77, 4), (4, 81, 4), (8, 84, 8)],
        &[(0, 84, 4), (4, 83, 4), (8, 79, 8)],
        &[(0, 83, 8), (8, 86, 8)],
    ];
    let mut bars = vec![];
    for i in 0..8 {
        bars.push(bar(a[i % 4], if i < 4 { 1 } else { 2 }, true, true, false, &[]));
    }
    for i in 0..8 {
        bars.push(bar(a[i % 4], 2, true, true, true, &[]));
    }
    for i in 0..8 {
        bars.push(bar(b[i], 2, true, true, i >= 4, lead_b[i]));
    }
    for i in 0..8 {
        bars.push(bar(a[i % 4], 3, true, true, true, lead_a[i]));
    }
    Song { bpm: 110.0, bars, bass_8ths: false, bright: 0.8, lead_vol: 0.8 }
}

fn song_boss() -> Song {
    let p = ["Dm", "Bb", "Gm", "A"];
    let lead: [&[(u32, i32, u32)]; 4] = [
        &[(0, 74, 2), (2, 77, 2), (4, 81, 4), (8, 79, 2), (10, 77, 2), (12, 76, 4)],
        &[(0, 77, 4), (4, 74, 4), (8, 70, 8)],
        &[(0, 79, 2), (2, 77, 2), (4, 74, 4), (8, 70, 4), (12, 74, 4)],
        &[(0, 73, 8), (8, 76, 4), (12, 81, 4)],
    ];
    let mut bars = vec![];
    for i in 0..16 {
        let l: &[(u32, i32, u32)] = if i >= 8 { lead[i % 4] } else { &[] };
        bars.push(bar(p[i % 4], if i < 2 { 1 } else { 3 }, true, true, i >= 4, l));
    }
    Song { bpm: 132.0, bars, bass_8ths: true, bright: 1.0, lead_vol: 0.85 }
}

fn song_attract() -> Song {
    let p = ["Am", "F", "C", "G", "Dm", "F", "Am", "G"];
    let mel: [&[(u32, i32, u32)]; 8] = [
        &[(0, 76, 8), (8, 72, 8)],
        &[(0, 77, 12)],
        &[(0, 79, 8), (8, 76, 8)],
        &[(0, 74, 12)],
        &[(0, 77, 8), (8, 74, 8)],
        &[(0, 72, 12)],
        &[(0, 76, 8), (8, 81, 8)],
        &[(0, 79, 16)],
    ];
    let mut bars = vec![];
    for i in 0..16 {
        let l: &[(u32, i32, u32)] = if i >= 8 { mel[i % 8] } else { &[] };
        bars.push(bar(p[i % 8], if i < 4 { 0 } else { 1 }, i >= 4, true, true, l));
    }
    Song { bpm: 96.0, bars, bass_8ths: true, bright: 0.5, lead_vol: 0.55 }
}

// ───────────────────────── loading & playback ─────────────────────────

pub struct Rendered {
    sfx: Vec<Vec<u8>>,
    steps: Vec<Vec<u8>>,
    music: Vec<Vec<u8>>,
}

impl Rendered {
    /// Debug aid: write every rendered sound to `dir` as WAV files.
    pub fn dump(&self, dir: &str) {
        let _ = std::fs::create_dir_all(dir);
        for (i, b) in self.sfx.iter().enumerate() {
            let _ = std::fs::write(format!("{dir}/sfx{i:02}.wav"), b);
        }
        for (i, b) in self.music.iter().enumerate() {
            let _ = std::fs::write(format!("{dir}/music{i}.wav"), b);
        }
    }
}

/// Render everything on worker threads; join the handle when it's needed.
pub fn render_all() -> std::thread::JoinHandle<Rendered> {
    std::thread::spawn(|| {
        let songs: [fn() -> Song; 3] = [song_attract, song_play, song_boss];
        let music_threads: Vec<_> = songs.iter().map(|&f| std::thread::spawn(move || wav(&render_song(&f())))).collect();
        let fx: Vec<fn() -> Buf> = vec![
            sfx_shoot,
            sfx_eshoot,
            || explosion(0.9, 70.0, 0.8, 7, 0.4),
            || explosion(2.2, 42.0, 1.0, 11, 1.0),
            sfx_die,
            sfx_dive,
            sfx_power,
            sfx_life,
            sfx_hit,
            sfx_ufo,
            sfx_start,
            sfx_warp,
            sfx_nova,
            sfx_blip,
            sfx_clear,
        ];
        let sfx_threads: Vec<_> = fx.into_iter().map(|f| std::thread::spawn(move || wav(&f()))).collect();
        let steps = sfx_steps().iter().map(wav).collect();
        Rendered {
            sfx: sfx_threads.into_iter().map(|t| t.join().unwrap()).collect(),
            steps,
            music: music_threads.into_iter().map(|t| t.join().unwrap()).collect(),
        }
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Track {
    Attract = 0,
    Play = 1,
    Boss = 2,
}

pub struct Sfx {
    pub shoot: Sound,
    pub eshoot: Sound,
    pub boom: Sound,
    pub big_boom: Sound,
    pub die: Sound,
    pub dive: Sound,
    pub power: Sound,
    pub life: Sound,
    pub hit: Sound,
    pub steps: Vec<Sound>,
    pub ufo: Sound,
    pub start: Sound,
    pub warp: Sound,
    pub nova: Sound,
    pub blip: Sound,
    pub clear: Sound,
    tracks: Vec<Sound>,
    current: Option<Track>,
    cur_vol: f32,
    pub muted: bool,
    pub sfx_gain: f32,
    pub music_gain: f32,
}

async fn load(b: &[u8]) -> Sound {
    load_sound_from_bytes(b).await.expect("synth sound")
}

impl Sfx {
    pub async fn new(r: Rendered) -> Sfx {
        let mut s = vec![];
        for b in &r.sfx {
            s.push(load(b).await);
        }
        let mut steps = vec![];
        for b in &r.steps {
            steps.push(load(b).await);
        }
        let mut tracks = vec![];
        for b in &r.music {
            tracks.push(load(b).await);
        }
        let mut it = s.into_iter();
        let mut n = || it.next().unwrap();
        Sfx {
            shoot: n(),
            eshoot: n(),
            boom: n(),
            big_boom: n(),
            die: n(),
            dive: n(),
            power: n(),
            life: n(),
            hit: n(),
            ufo: n(),
            start: n(),
            warp: n(),
            nova: n(),
            blip: n(),
            clear: n(),
            steps,
            tracks,
            current: None,
            cur_vol: 0.0,
            muted: false,
            sfx_gain: 0.8,
            music_gain: 0.7,
        }
    }

    pub fn play(&self, s: &Sound, vol: f32) {
        if !self.muted && self.sfx_gain > 0.0 {
            play_sound(s, PlaySoundParams { looped: false, volume: vol * self.sfx_gain });
        }
    }

    pub fn loop_start(&self, s: &Sound, vol: f32) {
        if !self.muted && self.sfx_gain > 0.0 {
            play_sound(s, PlaySoundParams { looped: true, volume: vol * self.sfx_gain });
        }
    }

    pub fn stop(&self, s: &Sound) {
        stop_sound(s);
    }

    /// Cross-fades between music tracks. Call every simulation step.
    pub fn music(&mut self, want: Option<Track>, vol: f32, dt: f32) {
        let want = if self.muted || self.music_gain <= 0.0 { None } else { want };
        let target = vol * self.music_gain;
        if want != self.current {
            self.cur_vol -= dt * 1.6;
            if let Some(t) = self.current {
                set_sound_volume(&self.tracks[t as usize], self.cur_vol.max(0.0));
            }
            if self.cur_vol <= 0.0 || self.current.is_none() {
                if let Some(t) = self.current {
                    stop_sound(&self.tracks[t as usize]);
                }
                self.current = want;
                self.cur_vol = 0.0;
                if let Some(t) = want {
                    play_sound(&self.tracks[t as usize], PlaySoundParams { looped: true, volume: 0.0 });
                }
            }
        } else if let Some(t) = self.current {
            self.cur_vol += (target - self.cur_vol) * (1.0 - (-dt * 3.0).exp());
            set_sound_volume(&self.tracks[t as usize], self.cur_vol);
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if self.muted {
            for t in &self.tracks {
                stop_sound(t);
            }
            stop_sound(&self.ufo);
            self.current = None;
            self.cur_vol = 0.0;
        }
    }
}
