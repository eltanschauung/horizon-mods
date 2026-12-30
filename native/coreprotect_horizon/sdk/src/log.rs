//! The log: every logged change, with its strings kept once each, saved as lines appended to
//! `coreprotect/log.txt` in the world's folder and read back whole when the world opens.
//!
//! Lines: `S <id> <text>` names a string the first time it is used; `E <time> <user> <dim> <x>
//! <y> <z> <action> <old> <new> <nbt> <slot>` is a change (its number is its place among the `E`
//! lines); `R <entry> <0|1>` marks one rolled back or restored again. Fields are tab-separated.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What a change was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A block taken away: `old` is what was there, `new` what took its place.
    Break,
    /// A block put down: `old` is what it replaced, `new` the block.
    Place,
    /// One slot of a container: `old` is the stack that was there, `new` the one there after
    /// (as encoded item data; 0 for an empty slot), `slot` the slot.
    Container,
}

impl Action {
    fn code(self) -> u8 {
        match self {
            Action::Break => 0,
            Action::Place => 1,
            Action::Container => 2,
        }
    }

    fn from_code(code: u8) -> Option<Action> {
        match code {
            0 => Some(Action::Break),
            1 => Some(Action::Place),
            2 => Some(Action::Container),
            _ => None,
        }
    }
}

/// One change. Strings are ids into the log's string table (0: none).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Seconds since the Unix epoch.
    pub time: u64,
    pub user: u32,
    pub dim: u32,
    pub pos: [i32; 3],
    pub action: Action,
    pub old: u32,
    pub new: u32,
    /// The block entity's data before a break (encoded), for a rollback to put back.
    pub nbt: u32,
    pub slot: i32,
    /// Rolled back (and not restored since).
    pub rolled: bool,
}

#[derive(Default)]
pub struct Log {
    strings: Vec<String>,
    ids: HashMap<String, u32>,
    pub entries: Vec<Entry>,
    /// Lines not yet written.
    pending: String,
    file: Option<PathBuf>,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Log {
    pub fn new() -> Self {
        let mut log = Log::default();
        log.strings.push(String::new());
        log.ids.insert(String::new(), 0);
        log
    }

    /// The log kept in `dir`, read whole; an empty one if there is none yet.
    pub fn open(dir: &Path) -> Self {
        let file = dir.join("log.txt");
        let mut log = Log::new();
        if let Ok(text) = std::fs::read_to_string(&file) {
            log.read(&text);
        }
        log.file = Some(file);
        log
    }

    /// Takes in the lines of a saved log.
    pub fn read(&mut self, text: &str) {
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.first().copied() {
                Some("S") if f.len() >= 3 => {
                    let Ok(id) = f[1].parse::<u32>() else { continue };
                    let s = unescape(f[2]);
                    let at = id as usize;
                    if self.strings.len() <= at {
                        self.strings.resize(at + 1, String::new());
                    }
                    self.ids.insert(s.clone(), id);
                    self.strings[at] = s;
                }
                Some("E") if f.len() >= 12 => {
                    let n = |i: usize| f[i].parse::<i64>().ok();
                    let (Some(time), Some(user), Some(dim), Some(x), Some(y), Some(z), Some(action), Some(old), Some(new), Some(nbt), Some(slot)) =
                        (n(1), n(2), n(3), n(4), n(5), n(6), n(7), n(8), n(9), n(10), n(11))
                    else {
                        continue;
                    };
                    let Some(action) = Action::from_code(action as u8) else { continue };
                    self.entries.push(Entry {
                        time: time as u64,
                        user: user as u32,
                        dim: dim as u32,
                        pos: [x as i32, y as i32, z as i32],
                        action,
                        old: old as u32,
                        new: new as u32,
                        nbt: nbt as u32,
                        slot: slot as i32,
                        rolled: false,
                    });
                }
                Some("R") if f.len() >= 3 => {
                    if let (Ok(i), Ok(v)) = (f[1].parse::<usize>(), f[2].parse::<u8>())
                        && let Some(e) = self.entries.get_mut(i)
                    {
                        e.rolled = v == 1;
                    }
                }
                _ => {}
            }
        }
    }

    /// The id of `text`, made the first time it is asked for.
    pub fn intern(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(text.to_owned());
        self.ids.insert(text.to_owned(), id);
        self.pending.push_str(&format!("S\t{id}\t{}\n", escape(text)));
        id
    }

    /// The id of a string the log has already, if it has it.
    pub fn id_of(&self, text: &str) -> Option<u32> {
        self.ids.get(text).copied()
    }

    pub fn text(&self, id: u32) -> &str {
        self.strings.get(id as usize).map_or("", String::as_str)
    }

    pub fn push(&mut self, entry: Entry) {
        let e = &entry;
        let [x, y, z] = e.pos;
        self.pending.push_str(&format!(
            "E\t{}\t{}\t{}\t{x}\t{y}\t{z}\t{}\t{}\t{}\t{}\t{}\n",
            e.time,
            e.user,
            e.dim,
            e.action.code(),
            e.old,
            e.new,
            e.nbt,
            e.slot
        ));
        self.entries.push(entry);
    }

    /// Entry `i` is now rolled back (or, `false`, restored).
    pub fn set_rolled(&mut self, i: usize, rolled: bool) {
        if let Some(e) = self.entries.get_mut(i)
            && e.rolled != rolled
        {
            e.rolled = rolled;
            self.pending.push_str(&format!("R\t{i}\t{}\n", u8::from(rolled)));
        }
    }

    /// Writes what is new to the file.
    pub fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let Some(file) = &self.file else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file)
            && f.write_all(self.pending.as_bytes()).is_ok()
        {
            self.pending.clear();
        }
    }

    /// Forgets every change older than `before` (seconds since the epoch) and writes the log again
    /// from what is left, its strings with it. How many changes went.
    pub fn purge(&mut self, before: u64) -> usize {
        let old = std::mem::take(&mut self.entries);
        let gone = old.iter().filter(|e| e.time < before).count();
        let strings = std::mem::take(&mut self.strings);
        let mut fresh = Log::new();
        fresh.file = self.file.take();
        for e in old.into_iter().filter(|e| e.time >= before) {
            let mut map = |id: u32| if id == 0 { 0 } else { fresh.intern(strings.get(id as usize).map_or("", String::as_str)) };
            let entry = Entry { user: map(e.user), dim: map(e.dim), old: map(e.old), new: map(e.new), nbt: map(e.nbt), ..e };
            let rolled = entry.rolled;
            fresh.push(entry);
            if rolled {
                let i = fresh.entries.len() - 1;
                fresh.pending.push_str(&format!("R\t{i}\t1\n"));
            }
        }
        if let Some(file) = &fresh.file {
            let temp = file.with_extension("txt.new");
            if std::fs::write(&temp, &fresh.pending).is_ok() && std::fs::rename(&temp, file).is_ok() {
                fresh.pending.clear();
            }
        }
        *self = fresh;
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(log: &mut Log, user: &str, time: u64, action: Action) -> Entry {
        Entry {
            time,
            user: log.intern(user),
            dim: log.intern("minecraft:overworld"),
            pos: [1, -2, 3],
            action,
            old: log.intern("minecraft:stone"),
            new: log.intern("minecraft:air"),
            nbt: 0,
            slot: -1,
            rolled: false,
        }
    }

    #[test]
    fn a_log_reads_back_what_it_wrote() {
        let mut log = Log::new();
        let a = entry(&mut log, "Steve", 100, Action::Break);
        let b = entry(&mut log, "Alex\twith a tab", 200, Action::Place);
        log.push(a.clone());
        log.push(b.clone());
        log.set_rolled(1, true);
        let mut back = Log::new();
        back.read(&log.pending);
        assert_eq!(back.entries.len(), 2);
        assert_eq!(back.entries[0], a);
        assert!(back.entries[1].rolled);
        assert_eq!(back.text(back.entries[1].user), "Alex\twith a tab");
    }

    #[test]
    fn purging_keeps_the_newer_changes_and_their_strings() {
        let mut log = Log::new();
        let a = entry(&mut log, "Old", 100, Action::Break);
        let b = entry(&mut log, "New", 500, Action::Place);
        log.push(a);
        log.push(b);
        log.set_rolled(1, true);
        assert_eq!(log.purge(300), 1);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(log.text(log.entries[0].user), "New");
        assert!(log.entries[0].rolled);
        let mut back = Log::new();
        back.read(&log.pending);
        assert_eq!(back.text(back.entries[0].old), "minecraft:stone");
        assert!(back.entries[0].rolled);
    }
}
