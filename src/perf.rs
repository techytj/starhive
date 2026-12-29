//! Frame-rate tools, the same ones Horizon Breaker uses:
//!   * `FpsMeter`: the on-screen counter (frames per second and the slowest frame in
//!     the last half second), switched on in the settings or with Ctrl+Shift+F
//!     (Cmd+Shift+F on a Mac).
//!   * `Bench`: `--bench [seconds]` plays with vsync off and prints how long frames
//!     really take, so slow spots show up as numbers rather than as a feeling.

use std::time::Instant;

#[derive(Default)]
pub struct Split {
    sim: f32,
    draw: f32,
    n: u32,
}

impl Split {
    pub fn add(&mut self, sim: f32, draw: f32) {
        self.sim += sim;
        self.draw += draw;
        self.n += 1;
    }

    /// Average milliseconds a frame spent in the game's own code, then start again.
    pub fn take(&mut self) -> String {
        let n = self.n.max(1) as f32 / 1000.0;
        let s = format!("sim {:.1} ms  draw {:.1} ms", self.sim / n, self.draw / n);
        *self = Split::default();
        s
    }
}

pub struct FpsMeter {
    acc: f32,
    frames: u32,
    worst: f32,
    pub fps: f32,
    pub worst_ms: f32,
}

impl FpsMeter {
    pub fn new() -> Self {
        FpsMeter { acc: 0.0, frames: 0, worst: 0.0, fps: 0.0, worst_ms: 0.0 }
    }

    pub fn tick(&mut self, dt: f32) {
        self.acc += dt;
        self.frames += 1;
        self.worst = self.worst.max(dt);
        if self.acc >= 0.5 {
            self.fps = self.frames as f32 / self.acc;
            self.worst_ms = self.worst * 1000.0;
            self.acc = 0.0;
            self.frames = 0;
            self.worst = 0.0;
        }
    }

    pub fn label(&self) -> String {
        format!("{:.0} FPS  ·  worst {:.1} ms", self.fps, self.worst_ms)
    }
}

/// Is the FPS counter's shortcut (Ctrl+Shift+F, Cmd+Shift+F on a Mac) pressed?
pub fn toggle_pressed() -> bool {
    use macroquad::prelude::*;
    let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let ctrl = if cfg!(target_os = "macos") {
        is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper)
    } else {
        is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl)
    };
    shift && ctrl && is_key_pressed(KeyCode::F)
}

/// `--bench [seconds]` on the command line (default 20 s).
pub fn bench_secs() -> Option<f32> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--bench")?;
    Some(args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(20.0))
}

/// Records every frame's length (vsync off) and the time spent in update and draw.
pub struct Bench {
    pub secs: f32,
    start: Instant,
    last: Instant,
    frame: Vec<f32>,
    work: Vec<f32>,
    mark: Instant,
    scenes: Vec<(String, usize)>,
}

impl Bench {
    pub fn new(secs: f32) -> Self {
        let now = Instant::now();
        Bench { secs, start: now, last: now, frame: vec![], work: vec![], mark: now, scenes: vec![] }
    }

    /// Call at the start of a frame's work.
    pub fn begin(&mut self) {
        self.mark = Instant::now();
    }

    /// Call just before next_frame(); true once the time is up (results printed).
    pub fn end(&mut self) -> bool {
        let now = Instant::now();
        self.work.push((now - self.mark).as_secs_f32() * 1000.0);
        self.frame.push((now - self.last).as_secs_f32() * 1000.0);
        self.last = now;
        if (now - self.start).as_secs_f32() < self.secs {
            return false;
        }
        self.report();
        true
    }

    /// Start a new named section of the run (results are also given per section).
    pub fn scene(&mut self, name: &str) {
        self.scenes.push((name.to_string(), self.frame.len()));
    }

    pub fn elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    fn line(name: &str, f: &[f32], w: &[f32]) {
        if f.is_empty() {
            return;
        }
        let pct = |v: &[f32], p: f32| {
            let mut s = v.to_vec();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            s[((s.len() - 1) as f32 * p).round() as usize]
        };
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let worst = f.iter().cloned().fold(0.0, f32::max);
        println!(
            "{name:<14} frames {:>6}  avg {:>6.2} ms ({:>5.0} FPS)  p99 {:>6.2} ms  worst {:>6.2} ms  cpu avg {:>5.2} ms p99 {:>5.2} ms",
            f.len(),
            avg(f),
            1000.0 / avg(f),
            pct(f, 0.99),
            worst,
            avg(w),
            pct(w, 0.99)
        );
    }

    fn report(&self) {
        // the first frames pay for loading: leave them out
        let skip = 10.min(self.frame.len());
        println!("bench: vsync off, {:.1} s", self.elapsed());
        let mut bounds: Vec<(String, usize, usize)> = vec![];
        for (k, (name, at)) in self.scenes.iter().enumerate() {
            let end = self.scenes.get(k + 1).map(|s| s.1).unwrap_or(self.frame.len());
            bounds.push((name.clone(), (*at).max(skip), end));
        }
        for (name, a, b) in &bounds {
            if b > a {
                Self::line(name, &self.frame[*a..*b], &self.work[*a..*b]);
            }
        }
        Self::line("ALL", &self.frame[skip..], &self.work[skip..]);
    }
}

/// Android: a line in the system log (adb logcat -s GameFps), the only way to see a
/// TV box's frame rate. Elsewhere it does nothing.
pub fn log(msg: &str) {
    #[cfg(target_os = "android")]
    {
        extern "C" {
            fn __android_log_write(prio: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32;
        }
        if let Ok(text) = std::ffi::CString::new(msg) {
            unsafe {
                __android_log_write(4, c"GameFps".as_ptr(), text.as_ptr());
            }
        }
    }
    let _ = msg;
}
