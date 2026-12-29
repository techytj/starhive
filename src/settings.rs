//! Operator settings ("DIP switches") and bookkeeping, saved to
//! ~/.local/share/starhive/settings.txt as key=value lines.

use std::path::PathBuf;

#[derive(Clone)]
pub struct Settings {
    pub lives: i32,         // 1..=7
    pub bonus: usize,       // index into BONUS
    pub difficulty: usize,  // EASY NORMAL HARD HARDEST
    pub enemy_speed: usize, // SLOW NORMAL FAST
    pub enemy_fire: usize,  // LOW NORMAL HIGH
    pub drops: usize,       // LOW NORMAL HIGH
    pub warp: bool,
    pub continues: u32, // per game, 0..=MAX_CONTINUES; 0 = off
    pub coin_mode: bool, // false = FREE PLAY
    pub start_stage: u32,
    pub demo_sound: bool,
    pub music_vol: i32, // 0..=10
    pub sfx_vol: i32,   // 0..=10
    pub crt: bool,
    pub fullscreen: bool,
    pub orbit_direct: bool,
    pub arcade_shots: bool,
    pub show_fps: bool,
    // bookkeeping
    pub games: u32,
    pub play_secs: f64,
    pub coins: u32,
    pub continues_used: u32,
}

pub const BONUS: [(&str, u32, u32); 4] = [
    ("20K / EVERY 70K", 20000, 70000),
    ("30K / EVERY 80K", 30000, 80000),
    ("50K / EVERY 100K", 50000, 100000),
    ("NONE", 0, 0),
];
pub const MAX_CONTINUES: u32 = 9;
pub const DIFFICULTY: [&str; 4] = ["EASY", "NORMAL", "HARD", "HARDEST"];
pub const LEVEL3: [&str; 3] = ["LOW", "NORMAL", "HIGH"];
pub const SPEED3: [&str; 3] = ["SLOW", "NORMAL", "FAST"];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lives: 3,
            bonus: 0,
            difficulty: 1,
            enemy_speed: 1,
            enemy_fire: 1,
            drops: 1,
            warp: true,
            continues: 2,
            coin_mode: false,
            start_stage: 1,
            demo_sound: true,
            music_vol: 7,
            sfx_vol: 8,
            crt: false,
            fullscreen: false,
            orbit_direct: true,
            arcade_shots: true,
            show_fps: false,
            games: 0,
            play_secs: 0.0,
            coins: 0,
            continues_used: 0,
        }
    }
}

/// Per-user save folder: %APPDATA%\\STARHIVE on Windows,
/// ~/Library/Application Support/STARHIVE on macOS, $XDG_DATA_HOME/starhive
/// (default ~/.local/share/starhive) elsewhere.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    return crate::android::files_dir();
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("STARHIVE"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library/Application Support/STARHIVE"));
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".local/share")))
        .map(|b| b.join("starhive"))
}

fn file() -> Option<PathBuf> {
    Some(data_dir()?.join("settings.txt"))
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) else { return s };
        let mut fresh = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let n = |max: usize| v.parse::<usize>().ok().filter(|&x| x < max);
            let b = v == "1" || v == "true";
            match k {
                "lives" => s.lives = v.parse().unwrap_or(3).clamp(1, 7),
                "bonus" => s.bonus = n(BONUS.len()).unwrap_or(1),
                "difficulty" => s.difficulty = n(DIFFICULTY.len()).unwrap_or(1),
                "enemy_speed" => s.enemy_speed = n(3).unwrap_or(1),
                "enemy_fire" => s.enemy_fire = n(3).unwrap_or(1),
                "drops" => s.drops = n(3).unwrap_or(1),
                "warp" => s.warp = b,
                // before 0.5.1 this was only on or off: off stays off, on gets the limit
                "continues" if !b => s.continues = 0,
                "continue_limit" => s.continues = v.parse().unwrap_or(2).min(MAX_CONTINUES),
                "coin_mode" => s.coin_mode = b,
                "start_stage" => s.start_stage = v.parse().unwrap_or(1).clamp(1, 30),
                "demo_sound" => s.demo_sound = b,
                "music_vol" => s.music_vol = v.parse().unwrap_or(7).clamp(0, 10),
                "sfx_vol" => s.sfx_vol = v.parse().unwrap_or(8).clamp(0, 10),
                "crt" => s.crt = b,
                "fullscreen" => s.fullscreen = b,
                "orbit_direct" => s.orbit_direct = b,
                "arcade_shots" => s.arcade_shots = b,
                "v" => fresh = v == "2",
                "show_fps" => s.show_fps = b,
                "games" => s.games = v.parse().unwrap_or(0),
                "play_secs" => s.play_secs = v.parse().unwrap_or(0.0),
                "coins" => s.coins = v.parse().unwrap_or(0),
                "continues_used" => s.continues_used = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        if !fresh {
            // saved before 0.5: move to the new look and the arcade rules once
            let d = Settings::default();
            (s.crt, s.bonus, s.arcade_shots) = (d.crt, d.bonus, d.arcade_shots);
        }
        s
    }

    pub fn save(&self) {
        let Some(f) = file() else { return };
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let b = |x: bool| if x { 1 } else { 0 };
        let body = format!(
            "v=2\nlives={}\nbonus={}\ndifficulty={}\nenemy_speed={}\nenemy_fire={}\ndrops={}\nwarp={}\ncontinue_limit={}\ncoin_mode={}\nstart_stage={}\ndemo_sound={}\nmusic_vol={}\nsfx_vol={}\ncrt={}\nfullscreen={}\norbit_direct={}\narcade_shots={}\nshow_fps={}\ngames={}\nplay_secs={:.0}\ncoins={}\ncontinues_used={}\n",
            self.lives, self.bonus, self.difficulty, self.enemy_speed, self.enemy_fire, self.drops,
            b(self.warp), self.continues, b(self.coin_mode), self.start_stage, b(self.demo_sound),
            self.music_vol, self.sfx_vol, b(self.crt), b(self.fullscreen), b(self.orbit_direct), b(self.arcade_shots), b(self.show_fps),
            self.games, self.play_secs, self.coins, self.continues_used
        );
        let _ = std::fs::write(f, body);
    }

    /// Added to the stage-based difficulty curve.
    pub fn diff_offset(&self) -> f32 {
        [-2.0, 0.0, 3.0, 6.0][self.difficulty]
    }
    pub fn speed_mul(&self) -> f32 {
        [0.85, 1.0, 1.18][self.enemy_speed]
    }
    pub fn fire_mul(&self) -> f32 {
        [0.6, 1.0, 1.45][self.enemy_fire]
    }
    pub fn drop_mul(&self) -> f32 {
        [0.5, 1.0, 1.8][self.drops]
    }
}
