//! Top-five high score table with arcade initials, saved in the per-user data folder (see settings::data_dir).

use std::path::PathBuf;

pub struct Scores {
    pub table: Vec<(String, u32)>,
    /// OVERDRIVE keeps its own table
    pub over: Vec<(String, u32)>,
}

fn file(over: bool) -> Option<PathBuf> {
    Some(crate::settings::data_dir()?.join(if over { "overdrive.txt" } else { "scores.txt" }))
}

fn read(over: bool) -> Vec<(String, u32)> {
    let mut table: Vec<(String, u32)> = file(over)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| {
            s.lines()
                .filter_map(|l| {
                    let (n, v) = l.split_once(' ')?;
                    Some((n.chars().take(3).collect(), v.trim().parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    if table.is_empty() {
        let k = if over { 4 } else { 1 };
        table = [("NOV", 50000), ("ACE", 40000), ("ZAP", 30000), ("RAD", 20000), ("HIV", 10000)].map(|(n, v)| (n.into(), v * k)).to_vec();
    }
    table.sort_by(|a, b| b.1.cmp(&a.1));
    table.truncate(5);
    table
}

impl Scores {
    pub fn load() -> Scores {
        Scores { table: read(false), over: read(true) }
    }

    pub fn reset() -> Scores {
        for o in [false, true] {
            if let Some(f) = file(o) {
                let _ = std::fs::remove_file(f);
            }
        }
        Scores::load()
    }

    fn pick(&self, over: bool) -> &Vec<(String, u32)> {
        if over { &self.over } else { &self.table }
    }

    pub fn best(&self, over: bool) -> u32 {
        self.pick(over).first().map(|e| e.1).unwrap_or(0)
    }

    pub fn qualifies(&self, over: bool, score: u32) -> bool {
        let t = self.pick(over);
        score > 0 && (t.len() < 5 || score > t.last().unwrap().1)
    }

    pub fn insert(&mut self, over: bool, name: String, score: u32) {
        let t = if over { &mut self.over } else { &mut self.table };
        t.push((name, score));
        t.sort_by(|a, b| b.1.cmp(&a.1));
        t.truncate(5);
        if let Some(f) = file(over) {
            if let Some(dir) = f.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let body: String = t.iter().map(|(n, s)| format!("{n} {s}\n")).collect();
            let _ = std::fs::write(f, body);
        }
    }
}
