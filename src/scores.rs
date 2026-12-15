//! Top-five high score table with arcade initials, saved under ~/.local/share/starhive.

use std::path::PathBuf;

pub struct Scores {
    pub table: Vec<(String, u32)>,
}

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("starhive").join("scores.txt"))
}

impl Scores {
    pub fn load() -> Scores {
        let mut table: Vec<(String, u32)> = file()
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
            table = vec![
                ("NOV".into(), 50000),
                ("ACE".into(), 40000),
                ("ZAP".into(), 30000),
                ("RAD".into(), 20000),
                ("HIV".into(), 10000),
            ];
        }
        table.sort_by(|a, b| b.1.cmp(&a.1));
        table.truncate(5);
        Scores { table }
    }

    pub fn reset() -> Scores {
        if let Some(f) = file() {
            let _ = std::fs::remove_file(f);
        }
        Scores::load()
    }

    pub fn best(&self) -> u32 {
        self.table.first().map(|e| e.1).unwrap_or(0)
    }

    pub fn qualifies(&self, score: u32) -> bool {
        score > 0 && (self.table.len() < 5 || score > self.table.last().unwrap().1)
    }

    pub fn insert(&mut self, name: String, score: u32) {
        self.table.push((name, score));
        self.table.sort_by(|a, b| b.1.cmp(&a.1));
        self.table.truncate(5);
        if let Some(f) = file() {
            if let Some(dir) = f.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let body: String = self.table.iter().map(|(n, s)| format!("{n} {s}\n")).collect();
            let _ = std::fs::write(f, body);
        }
    }
}
