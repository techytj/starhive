// Android TV (NVIDIA Shield) support.
//
// miniquad hands Android key presses to the game as keyboard keys, which loses the
// controller's buttons (they arrive as "unknown") and never passes on the sticks.
// The APK's activity (packaging/android/ShieldPad.java) catches every controller and
// remote event first and calls the two functions below; the input code reads them
// back once a frame with `take`.

/// Buttons pressed since the last frame (Xbox names; the Shield controller matches).
#[derive(Default, Clone, Copy, Debug)]
pub struct Pressed {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub start: bool,
    pub lb: bool,
    pub rb: bool,
    pub rt: bool,
    pub lt: bool,
    pub back: bool,
    /// d-pad taps: x right +1, y up +1
    pub dpad: (i32, i32),
}

/// What is held now: sticks (y up) and the d-pad.
#[derive(Default, Clone, Copy, Debug)]
pub struct Held {
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub dx: i32,
    pub dy: i32,
    /// the A / X / R1 buttons or the right trigger held (fire)
    pub fire: bool,
    /// Select (Back/View) and Start held together
    pub service: bool,
}

fn radial(x: f32, y: f32, dead: f32) -> (f32, f32) {
    if x * x + y * y < dead * dead {
        (0.0, 0.0)
    } else {
        (x, y)
    }
}
use std::sync::Mutex;

#[derive(Default)]
struct State {
    pressed: Pressed,
    /// the Back key since the last frame (pause in play, back out in menus)
    back_key: bool,
    any: bool,
    // held: d-pad keys and the d-pad "hat" axes, sticks, triggers
    key_dx: i32,
    key_dy: i32,
    hat: (f32, f32),
    sticks: [f32; 4],
    lt: f32,
    rt: f32,
    /// fire-type buttons held down (bit per button)
    fire_held: u8,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

// Android key codes (android.view.KeyEvent)
const KEY_BACK: i32 = 4;
const DPAD_UP: i32 = 19;
const DPAD_DOWN: i32 = 20;
const DPAD_LEFT: i32 = 21;
const DPAD_RIGHT: i32 = 22;
const DPAD_CENTER: i32 = 23;
const BUTTON_A: i32 = 96;
const BUTTON_B: i32 = 97;
const BUTTON_X: i32 = 99;
const BUTTON_Y: i32 = 100;
const BUTTON_L1: i32 = 102;
const BUTTON_R1: i32 = 103;
const BUTTON_L2: i32 = 104;
const BUTTON_R2: i32 = 105;
const BUTTON_START: i32 = 108;
const BUTTON_SELECT: i32 = 109;
const MEDIA_PLAY_PAUSE: i32 = 85;

/// ShieldPad.key(code, down): a controller or remote button went down or up.
#[no_mangle]
pub extern "C" fn Java_rust_starhive_ShieldPad_key(_env: *mut std::ffi::c_void, _class: *mut std::ffi::c_void, code: i32, down: i32) {
    let down = down != 0;
    with(|s| {
        if down {
            s.any = true;
        }
        let p = &mut s.pressed;
        match code {
            DPAD_UP | DPAD_DOWN => {
                let d = if code == DPAD_UP { 1 } else { -1 };
                if down {
                    s.key_dy = d;
                    p.dpad.1 = d;
                } else if s.key_dy == d {
                    s.key_dy = 0;
                }
            }
            DPAD_LEFT | DPAD_RIGHT => {
                let d = if code == DPAD_RIGHT { 1 } else { -1 };
                if down {
                    s.key_dx = d;
                    p.dpad.0 = d;
                } else if s.key_dx == d {
                    s.key_dx = 0;
                }
            }
            BUTTON_A | DPAD_CENTER | BUTTON_X | BUTTON_R1 | BUTTON_START | BUTTON_SELECT if !down => {
                let bit = match code { BUTTON_X => 2, BUTTON_R1 => 4, BUTTON_START => 8, BUTTON_SELECT => 16, _ => 1 };
                s.fire_held &= !bit;
            }
            _ if !down => {}
            BUTTON_A | DPAD_CENTER => {
                p.a = true;
                s.fire_held |= 1;
            }
            BUTTON_B => p.b = true,
            BUTTON_X => {
                p.x = true;
                s.fire_held |= 2;
            }
            BUTTON_Y => p.y = true,
            BUTTON_L1 => p.lb = true,
            BUTTON_R1 => {
                p.rb = true;
                s.fire_held |= 4;
            }
            BUTTON_L2 => p.lt = true,
            BUTTON_R2 => p.rt = true,
            BUTTON_START | MEDIA_PLAY_PAUSE => {
                p.start = true;
                if code == BUTTON_START {
                    s.fire_held |= 8;
                }
            }
            BUTTON_SELECT => {
                p.back = true;
                s.fire_held |= 16;
            }
            KEY_BACK => s.back_key = true,
            _ => {}
        }
    });
}

/// ShieldPad.axes(...): the sticks (Android's y points down), the d-pad hat and the
/// triggers moved.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn Java_rust_starhive_ShieldPad_axes(_env: *mut std::ffi::c_void, _class: *mut std::ffi::c_void, lx: f32, ly: f32, rx: f32, ry: f32, hx: f32, hy: f32, lt: f32, rt: f32) {
    with(|s| {
        // a hat or trigger pushed in counts as a press, once
        let hat = (hx.round(), -hy.round());
        if hat.0 != 0.0 && hat.0 != s.hat.0 {
            s.pressed.dpad.0 = hat.0 as i32;
        }
        if hat.1 != 0.0 && hat.1 != s.hat.1 {
            s.pressed.dpad.1 = hat.1 as i32;
        }
        if lt > 0.5 && s.lt <= 0.5 {
            s.pressed.lt = true;
        }
        if rt > 0.5 && s.rt <= 0.5 {
            s.pressed.rt = true;
        }
        if hat != s.hat || (lt > 0.5) != (s.lt > 0.5) || (rt > 0.5) != (s.rt > 0.5) {
            s.any = true;
        }
        s.hat = hat;
        s.sticks = [lx, -ly, rx, -ry];
        s.lt = lt;
        s.rt = rt;
    });
}

/// This frame's controller input: buttons pressed since the last call, what's held,
/// whether anything was touched, and whether Back was pressed.
pub fn take(dead_zone: f32) -> (Pressed, Held, bool, bool) {
    with(|s| {

        // a tap shorter than a frame still counts as held for this one frame
        let pick = |key: i32, tap: i32, hat: f32| if key != 0 { key } else if tap != 0 { tap } else { hat as i32 };
        let dx = pick(s.key_dx, s.pressed.dpad.0, s.hat.0);
        let dy = pick(s.key_dy, s.pressed.dpad.1, s.hat.1);
        // (a round dead zone, so aims just off straight up / across still register)
        let (lx, ly) = radial(s.sticks[0], s.sticks[1], dead_zone);
        let (rx, ry) = radial(s.sticks[2], s.sticks[3], dead_zone);
        let h = Held { lx, ly, rx, ry, dx, dy, fire: s.fire_held & 7 != 0 || s.rt > 0.5, service: s.fire_held & 24 == 24 };
        let out = (std::mem::take(&mut s.pressed), h, std::mem::take(&mut s.any), std::mem::take(&mut s.back_key));
        out
    })
}

/// The app's private files folder (/data/data/<package>/files): where the game keeps
/// its settings and scores.
pub fn files_dir() -> Option<std::path::PathBuf> {
    let cmd = std::fs::read("/proc/self/cmdline").ok()?;
    let pkg = String::from_utf8_lossy(cmd.split(|&b| b == 0).next()?).trim().to_string();
    if pkg.is_empty() || pkg.contains('/') {
        return None;
    }
    let dir = std::path::PathBuf::from(format!("/data/data/{pkg}/files"));
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// The in-app updater: open Android's installer on a downloaded, checked APK (in
/// files/updates; MainActivity.installApk in packaging/android). Call from the game's
/// own thread. 0: the installer is open, 1: Android first wants the "install unknown
/// apps" permission (its setting was opened), 2: it didn't work.
pub fn install_apk(path: &str) -> i32 {
    use macroquad::miniquad::native::android::{attach_jni_env, ACTIVITY};
    let Ok(cpath) = std::ffi::CString::new(path) else { return 2 };
    unsafe {
        let env = attach_jni_env();
        let activity = ACTIVITY;
        if env.is_null() || activity.is_null() {
            return 2;
        }
        let f = &**env;
        let (Some(new_str), Some(class_of), Some(method), Some(call_int), Some(exc_check), Some(exc_clear), Some(del)) =
            (f.NewStringUTF, f.GetObjectClass, f.GetMethodID, f.CallIntMethod, f.ExceptionCheck, f.ExceptionClear, f.DeleteLocalRef)
        else {
            return 2;
        };
        let jpath = new_str(env, cpath.as_ptr());
        let class = class_of(env, activity);
        let mid = method(env, class, c"installApk".as_ptr(), c"(Ljava/lang/String;)I".as_ptr());
        let r = if mid.is_null() { 2 } else { call_int(env, activity, mid, jpath) };
        if exc_check(env) != 0 {
            exc_clear(env);
            del(env, jpath);
            del(env, class);
            return 2;
        }
        del(env, jpath);
        del(env, class);
        r
    }
}

/// Exit game: close the activity and its task (back to the TV's home screen), then end
/// the process so the next start is a fresh one.
pub fn finish_app() {
    use macroquad::miniquad::native::android::{attach_jni_env, ACTIVITY};
    unsafe {
        let env = attach_jni_env();
        let activity = ACTIVITY;
        if !env.is_null() && !activity.is_null() {
            let f = &**env;
            if let (Some(class_of), Some(method), Some(call), Some(exc_check), Some(exc_clear)) = (f.GetObjectClass, f.GetMethodID, f.CallVoidMethod, f.ExceptionCheck, f.ExceptionClear) {
                let class = class_of(env, activity);
                let mid = method(env, class, c"finishAndRemoveTask".as_ptr(), c"()V".as_ptr());
                if !mid.is_null() {
                    call(env, activity, mid);
                }
                if exc_check(env) != 0 {
                    exc_clear(env);
                }
            }
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::process::exit(0);
}

/// Test aid: a TV app gets no environment, so the STARHIVE_* test switches are read
/// from debug.starhive.* properties, which only `adb shell setprop` can set.
pub fn test_switches() {
    extern "C" {
        fn __system_property_get(name: *const std::ffi::c_char, value: *mut std::ffi::c_char) -> i32;
    }
    for key in ["STAGE", "GOD", "AUTOFIRE", "SCENE", "SPEED"] {
        let Ok(name) = std::ffi::CString::new(format!("debug.starhive.{}", key.to_lowercase())) else { continue };
        // PROP_VALUE_MAX is 92
        let mut buf = [0 as std::ffi::c_char; 92];
        let n = unsafe { __system_property_get(name.as_ptr(), buf.as_mut_ptr()) };
        if n > 0 {
            let v = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned();
            std::env::set_var(format!("STARHIVE_{key}"), v);
        }
    }
}
