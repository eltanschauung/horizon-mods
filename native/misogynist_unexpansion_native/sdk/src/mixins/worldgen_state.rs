// Misogynist Unexpansion's world generation settings, from `worldgen.cfg` in the mod's config
// folder: whether the deep dark keeps its sculk. Written with the defaults when missing; read again
// at most every ten seconds.

use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const FILE: &str = "worldgen.cfg";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    /// Whether the deep dark's sculk patches (sculk, sensors, shriekers) and sculk veins generate.
    pub(crate) sculk: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { sculk: true }
    }
}

pub(crate) fn text(s: Settings) -> String {
    format!(
        "# Minecraft Misogynist Unexpansion: the deep dark, in new terrain.\n\
         # sculk: on, the deep dark has its sculk, sensors and shriekers (and so its warden);\n\
         # off, it is bare deepslate caves and sculk is only crafted.\n\
         # Takes hold for terrain generated after the world is next opened.\n\
         # Delete this file to get the defaults back.\n\n\
         sculk = {}\n",
        if s.sculk { "on" } else { "off" },
    )
}

/// Reads a file in `text`'s form: a line it doesn't understand keeps its default.
pub(crate) fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "sculk" {
            match value.trim().to_ascii_lowercase().as_str() {
                "on" | "true" | "yes" | "kept" => s.sculk = true,
                "off" | "false" | "no" | "removed" => s.sculk = false,
                _ => {}
            }
        }
    }
    s
}

/// The settings now: the file's, read again when ten seconds have passed since the last read.
pub(crate) fn settings() -> Settings {
    static CACHE: Mutex<Option<(Instant, Settings)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else { return Settings::default() };
    if let Some((at, s)) = *cache
        && at.elapsed() < Duration::from_secs(10)
    {
        return s;
    }
    let s = read();
    *cache = Some((Instant::now(), s));
    s
}

fn read() -> Settings {
    if cfg!(test) {
        return Settings::default();
    }
    let Ok(dir) = std::env::current_dir() else { return Settings::default() };
    let dir = dir.join("config").join("misogynist_unexpansion_native");
    let path = dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let s = Settings::default();
            let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text(s)));
            s
        }
        Err(_) => Settings::default(),
    }
}
