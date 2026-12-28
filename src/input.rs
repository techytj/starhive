//! Keyboard + gamepad input, merged into one arcade-style control panel.
//!
//! Controller layout (Xbox naming):
//!   Left stick / D-pad  move, and navigate menus + initials
//!   A / X / RB          fire (hold for auto-fire)
//!   B / Y / RT / LT     NOVA bomb
//!   LB                  insert coin (coin mode)
//!   Back + Start (hold) operator setup menu   (B also steps back when entering initials)
//!   Start               start game / pause
//!   Back (View)         music on/off
//! Rumble is played on hits, explosions and NOVA when the pad supports it.

use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, Gilrs};
use macroquad::prelude::*;

#[derive(Default)]
pub struct Input {
    gil: Option<Gilrs>,
    pub axis_x: f32,
    /// Vertical stick/keys, down positive.
    pub axis_y: f32,
    pub fire: bool,
    pub nova_pressed: bool,
    pub start_pressed: bool,
    pub pause_pressed: bool,
    pub mute_pressed: bool,
    pub up_pressed: bool,
    pub down_pressed: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
    pub fire_pressed: bool,
    pub pad_name: Option<String>,
    pub coin_pressed: bool,
    pub service_pressed: bool,
    pub service_hold: bool,
    pub stick: (f32, f32),
    /// Aim vector in screen space (y down): pad stick/D-pad, or arrow keys when up/down is held.
    pub aim: Vec2,
    /// free flight: movement and aim, y down, up to length 1
    pub move2: Vec2,
    pub aim2: Vec2,
    pub mouse_down: bool,
    stick2: Vec2,
    pub last_input: String,
    pub held: Vec<String>,
    /// the TV remote's Back key (Android): works like Esc
    pub back_pressed: bool,
    stick_dir: (i8, i8),
    select_down: bool,
    select_combo: bool,
    rumbles: Vec<(Effect, f64)>,
}

const STICK_ON: f32 = 0.6;
const STICK_OFF: f32 = 0.35;

impl Input {
    pub fn new() -> Input {
        Input { gil: Gilrs::new().ok(), ..Default::default() }
    }

    pub fn poll(&mut self) {
        let k = |c: &[KeyCode]| c.iter().any(|&k| is_key_down(k));
        let p = |c: &[KeyCode]| c.iter().any(|&k| is_key_pressed(k));

        let mut x = 0.0;
        if k(&[KeyCode::Left, KeyCode::A]) {
            x -= 1.0;
        }
        if k(&[KeyCode::Right, KeyCode::D]) {
            x += 1.0;
        }
        let mut fire = k(&[KeyCode::Space, KeyCode::Z, KeyCode::J]);

        self.fire_pressed |= p(&[KeyCode::Space, KeyCode::Z, KeyCode::J]);
        self.nova_pressed |= p(&[KeyCode::X, KeyCode::LeftShift, KeyCode::RightShift, KeyCode::K]);
        self.start_pressed |= p(&[KeyCode::Enter, KeyCode::KpEnter, KeyCode::Key1]);
        self.pause_pressed |= p(&[KeyCode::P]);
        self.mute_pressed |= p(&[KeyCode::M]);
        self.coin_pressed |= p(&[KeyCode::Key5, KeyCode::C]);
        self.service_pressed |= p(&[KeyCode::F2, KeyCode::F9]);
        if let Some(kc) = get_last_key_pressed() {
            self.last_input = format!("KEY {:?}", kc);
        }
        self.held.clear();
        let mut service = false;
        self.up_pressed |= p(&[KeyCode::Up, KeyCode::W]);
        self.down_pressed |= p(&[KeyCode::Down, KeyCode::S]);
        self.left_pressed |= p(&[KeyCode::Left, KeyCode::A]);
        self.right_pressed |= p(&[KeyCode::Right, KeyCode::D]);

        if let Some(g) = self.gil.as_mut() {
            while let Some(ev) = g.next_event() {
                // Back toggles music on release, unless it was used in the Back+Start combo
                if let EventType::ButtonReleased(Button::Select, _) = ev.event {
                    if !self.select_combo {
                        self.mute_pressed = true;
                    }
                    self.select_down = false;
                    self.select_combo = false;
                }
                if let EventType::ButtonPressed(b, _) = ev.event {
                    self.last_input = format!("PAD {:?}", b);
                    match b {
                        Button::South | Button::West | Button::RightTrigger => self.fire_pressed = true,
                        Button::LeftTrigger => self.coin_pressed = true,
                        Button::East | Button::North | Button::RightTrigger2 | Button::LeftTrigger2 => {
                            self.nova_pressed = true
                        }
                        Button::Start | Button::Mode => {
                            if self.select_down {
                                self.select_combo = true;
                            } else {
                                self.start_pressed = true;
                            }
                        }
                        Button::Select => {
                            self.select_down = true;
                            self.select_combo = false;
                        }
                        Button::DPadUp => self.up_pressed = true,
                        Button::DPadDown => self.down_pressed = true,
                        Button::DPadLeft => self.left_pressed = true,
                        Button::DPadRight => self.right_pressed = true,
                        _ => {}
                    }
                }
            }
            self.pad_name = None;
            self.stick2 = Vec2::ZERO;
            let (mut sx, mut sy) = (0.0f32, 0.0f32);
            for (_, pad) in g.gamepads() {
                if !pad.is_connected() {
                    continue;
                }
                if self.pad_name.is_none() {
                    self.pad_name = Some(pad.name().to_string());
                }
                let r = vec2(pad.value(Axis::RightStickX), -pad.value(Axis::RightStickY));
                if r.length() > self.stick2.length() {
                    self.stick2 = r;
                }
                let ax = pad.value(Axis::LeftStickX);
                let ay = pad.value(Axis::LeftStickY);
                let dx = pad.value(Axis::DPadX);
                let dy = pad.value(Axis::DPadY);
                if ax.abs() > sx.abs() {
                    sx = ax;
                }
                if dx.abs() > sx.abs() {
                    sx = dx;
                }
                if ay.abs() > sy.abs() {
                    sy = ay;
                }
                if dy.abs() > sy.abs() {
                    sy = dy;
                }
                if pad.is_pressed(Button::DPadLeft) {
                    sx = -1.0;
                }
                if pad.is_pressed(Button::DPadRight) {
                    sx = 1.0;
                }
                if pad.is_pressed(Button::DPadUp) {
                    sy = 1.0;
                }
                if pad.is_pressed(Button::DPadDown) {
                    sy = -1.0;
                }
                if pad.is_pressed(Button::South) || pad.is_pressed(Button::West) || pad.is_pressed(Button::RightTrigger) {
                    fire = true;
                }
                if pad.is_pressed(Button::Select) && pad.is_pressed(Button::Start) {
                    service = true;
                }
                for b in [
                    Button::South, Button::East, Button::North, Button::West, Button::LeftTrigger, Button::RightTrigger,
                    Button::LeftTrigger2, Button::RightTrigger2, Button::Select, Button::Start, Button::Mode,
                    Button::LeftThumb, Button::RightThumb, Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight,
                ] {
                    if pad.is_pressed(b) {
                        self.held.push(format!("{:?}", b));
                    }
                }
            }
            // radial dead-zone with rescale, so small drift never moves the ship
            if sx.abs() > 0.15 {
                x += (sx.abs() - 0.15) / 0.85 * sx.signum();
            }
            // stick as menu buttons (with hysteresis so one push = one step)
            let hx = if sx > STICK_ON { 1 } else if sx < -STICK_ON { -1 } else if sx.abs() < STICK_OFF { 0 } else { self.stick_dir.0 };
            let hy = if sy > STICK_ON { 1 } else if sy < -STICK_ON { -1 } else if sy.abs() < STICK_OFF { 0 } else { self.stick_dir.1 };
            if hx != self.stick_dir.0 {
                if hx == 1 {
                    self.right_pressed = true;
                }
                if hx == -1 {
                    self.left_pressed = true;
                }
            }
            if hy != self.stick_dir.1 {
                if hy == 1 {
                    self.up_pressed = true; // gilrs: +Y is up
                }
                if hy == -1 {
                    self.down_pressed = true;
                }
            }
            self.stick_dir = (hx, hy);
            self.stick = (sx, sy);
        }
        // Android TV: the Shield controller and remote come through the activity
        #[cfg(target_os = "android")]
        {
            let (p, h, _, back) = crate::android::take(0.2);
            self.back_pressed |= back;
            self.fire_pressed |= p.a || p.x || p.rb || p.rt;
            self.nova_pressed |= p.b || p.y || p.lt;
            self.coin_pressed |= p.lb;
            if p.start && !h.service {
                self.start_pressed = true;
            }
            if p.back && !h.service {
                self.mute_pressed = true;
            }
            service |= h.service;
            fire |= h.fire;
            let sx = if h.dx != 0 { h.dx as f32 } else { h.lx };
            let sy = if h.dy != 0 { h.dy as f32 } else { h.ly };
            if sx.abs() > 0.15 {
                x += (sx.abs() - 0.15) / 0.85 * sx.signum();
            }
            let hx = if sx > STICK_ON { 1 } else if sx < -STICK_ON { -1 } else if sx.abs() < STICK_OFF { 0 } else { self.stick_dir.0 };
            let hy = if sy > STICK_ON { 1 } else if sy < -STICK_ON { -1 } else if sy.abs() < STICK_OFF { 0 } else { self.stick_dir.1 };
            self.right_pressed |= hx == 1 && self.stick_dir.0 != 1;
            self.left_pressed |= hx == -1 && self.stick_dir.0 != -1;
            self.up_pressed |= hy == 1 && self.stick_dir.1 != 1;
            self.down_pressed |= hy == -1 && self.stick_dir.1 != -1;
            self.stick_dir = (hx, hy);
            self.stick = (sx, sy);
            self.stick2 = vec2(h.rx, -h.ry);
            self.pad_name = Some("SHIELD CONTROLLER".into());
        }
        self.service_hold = service;
        self.axis_x = x.clamp(-1.0, 1.0);
        // aim vector for the orbit stage
        let pad = vec2(self.stick.0, -self.stick.1);
        let ky = (k(&[KeyCode::Down, KeyCode::S]) as i32 - k(&[KeyCode::Up, KeyCode::W]) as i32) as f32;
        self.axis_y = (-self.stick.1 + ky).clamp(-1.0, 1.0);
        let kx = (k(&[KeyCode::Right, KeyCode::D]) as i32 - k(&[KeyCode::Left, KeyCode::A]) as i32) as f32;
        self.aim = if pad.length() > 0.35 {
            pad
        } else if ky != 0.0 {
            vec2(kx, ky)
        } else {
            Vec2::ZERO
        };
        self.fire = fire;

        // free flight: WASD or the left stick moves; the right stick, arrows or
        // mouse aim. Holding fire hands the aiming over, so arrows can move too.
        let keys = |l, r, u, d| vec2(k(&[r]) as i32 as f32 - k(&[l]) as i32 as f32, k(&[d]) as i32 as f32 - k(&[u]) as i32 as f32);
        let wasd = keys(KeyCode::A, KeyCode::D, KeyCode::W, KeyCode::S);
        let arrows = keys(KeyCode::Left, KeyCode::Right, KeyCode::Up, KeyCode::Down);
        let hands_free = fire && wasd == Vec2::ZERO;
        self.move2 = if pad.length() > 0.18 { pad } else if hands_free { arrows } else { wasd }.clamp_length_max(1.0);
        self.aim2 = if self.stick2.length() > 0.35 { self.stick2.normalize() } else if hands_free { Vec2::ZERO } else { arrows.normalize_or_zero() };
        self.mouse_down = is_mouse_button_down(MouseButton::Left);

        let now = get_time();
        self.rumbles.retain(|(_, until)| *until > now);
    }

    /// Fire-and-forget rumble on every connected pad that supports force feedback.
    pub fn rumble(&mut self, strong: f32, weak: f32, ms: u32) {
        let Some(g) = self.gil.as_mut() else { return };
        let ids: Vec<_> = g.gamepads().filter(|(_, p)| p.is_connected() && p.is_ff_supported()).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return;
        }
        let sched = Replay { play_for: Ticks::from_ms(ms), ..Default::default() };
        let built = EffectBuilder::new()
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong { magnitude: (strong.clamp(0.0, 1.0) * 65535.0) as u16 },
                scheduling: sched,
                ..Default::default()
            })
            .add_effect(BaseEffect {
                kind: BaseEffectType::Weak { magnitude: (weak.clamp(0.0, 1.0) * 65535.0) as u16 },
                scheduling: sched,
                ..Default::default()
            })
            .gamepads(&ids)
            .finish(g);
        if let Ok(e) = built {
            if e.play().is_ok() {
                self.rumbles.push((e, get_time() + ms as f64 / 1000.0 + 0.1));
            }
        }
    }

    /// Edge-triggered buttons are consumed by the first simulation step of a frame.
    pub fn clear_pressed(&mut self) {
        self.coin_pressed = false;
        self.back_pressed = false;
        self.service_pressed = false;
        self.fire_pressed = false;
        self.nova_pressed = false;
        self.start_pressed = false;
        self.pause_pressed = false;
        self.mute_pressed = false;
        self.up_pressed = false;
        self.down_pressed = false;
        self.left_pressed = false;
        self.right_pressed = false;
    }
}
