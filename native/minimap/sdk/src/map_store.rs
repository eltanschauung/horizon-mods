//! The world map's chunk store. Only the regions near the player and the ones the open map
//! shows are held in full; every other region is a 32x32 thumbnail (one colour per chunk).
//! Files are read, decoded and written on one worker thread, never on the game thread.
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

// WMAP1/WMAP2 held colours from the old scanner, in the wrong channel order: they are
// ignored, and rebuilt from what the minimap shows.
const MAGIC: &[u8; 5] = b"WMAP3";
const THUMB_BYTES: usize = 1024 * 3;
const TILE_BYTES: usize = 256 * 3;
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Most full regions kept at once (about 0.8 MB each when fully explored).
pub const MAX_REGIONS: usize = 25;

/// One chunk's colours exactly as the minimap drew them, R G B (0,0,0 = nothing seen).
#[derive(Clone, PartialEq)]
pub struct Tile {
    pub rgb: [[u8; 3]; 256],
}

impl Tile {
    pub fn new() -> Box<Tile> {
        Box::new(Tile { rgb: [[0; 3]; 256] })
    }
    /// `i` is `z * 16 + x` in the chunk. A pure black pixel is kept as 1,1,1 so it counts as seen.
    pub fn set(&mut self, i: usize, rgb: [u8; 3]) {
        self.rgb[i] = if rgb == [0; 3] { [1; 3] } else { rgb };
    }
    /// 0xffRRGGBB, or 0 where nothing was seen.
    pub fn colour(&self, i: usize) -> u32 {
        pack(self.rgb[i])
    }
    fn thumb(&self) -> u32 {
        // The middle column, else the first seen one.
        let mid = self.colour(8 * 16 + 8);
        if mid != 0 { mid } else { self.rgb.iter().map(|c| pack(*c)).find(|c| *c != 0).unwrap_or(0) }
    }
}

fn pack(c: [u8; 3]) -> u32 {
    if c == [0; 3] { 0 } else { 0xff00_0000 | u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]) }
}

pub fn region_of(c: (i32, i32)) -> (i32, i32) {
    (c.0 >> 5, c.1 >> 5)
}

fn slot(c: (i32, i32)) -> usize {
    ((c.1 & 31) * 32 + (c.0 & 31)) as usize
}

struct Region {
    tiles: Vec<Option<Box<Tile>>>,
    ready: bool,
    dirty: bool,
}

impl Region {
    fn new(ready: bool) -> Region {
        Region { tiles: (0..1024).map(|_| None).collect(), ready, dirty: false }
    }
}

type Thumb = Box<[u32; 1024]>;

enum Job {
    Index { generation: u64, folder: PathBuf },
    Load { generation: u64, region: (i32, i32), path: PathBuf },
    Save { path: PathBuf, bytes: Vec<u8> },
}

enum Reply {
    Thumb { generation: u64, region: (i32, i32), thumb: Thumb },
    Loaded { generation: u64, region: (i32, i32), tiles: Vec<(usize, Box<Tile>)> },
    Done,
}

struct Worker {
    jobs: Sender<Job>,
    replies: Receiver<Reply>,
    pending: usize,
}

#[derive(Default)]
pub struct Store {
    folder: Option<PathBuf>,
    generation: u64,
    regions: HashMap<(i32, i32), Region>,
    thumbs: HashMap<(i32, i32), Thumb>,
    worker: Option<Worker>,
    saved: Option<Instant>,
}

pub fn region_file(folder: &Path, r: (i32, i32)) -> PathBuf {
    folder.join(format!("r.{}.{}.bin", r.0, r.1))
}

fn parse_name(name: &str) -> Option<(i32, i32)> {
    let mut parts = name.strip_suffix(".bin")?.strip_prefix("r.")?.split('.');
    let x = parts.next()?.parse().ok()?;
    let z = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((x, z))
}

pub fn encode(tiles: &[Option<Box<Tile>>]) -> Vec<u8> {
    let count = tiles.iter().flatten().count();
    let mut out = Vec::with_capacity(MAGIC.len() + THUMB_BYTES + count * (2 + TILE_BYTES));
    out.extend_from_slice(MAGIC);
    for t in tiles {
        let c = t.as_ref().map_or(0, |t| t.thumb());
        out.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    for (i, t) in tiles.iter().enumerate() {
        let Some(t) = t else { continue };
        out.push((i % 32) as u8);
        out.push((i / 32) as u8);
        for c in &t.rgb {
            out.extend_from_slice(c);
        }
    }
    out
}

/// The tiles of a WMAP3 region file, as (slot, tile). Older files give nothing.
pub fn decode(bytes: &[u8]) -> Vec<(usize, Box<Tile>)> {
    let mut out = Vec::new();
    if let Some(body) = bytes.strip_prefix(MAGIC).and_then(|b| b.get(THUMB_BYTES..)) {
        for rec in body.chunks_exact(2 + TILE_BYTES) {
            let mut t = Tile::new();
            for (i, c) in rec[2..].chunks_exact(3).enumerate() {
                t.rgb[i] = [c[0], c[1], c[2]];
            }
            out.push((usize::from(rec[1] & 31) * 32 + usize::from(rec[0] & 31), t));
        }
    }
    out
}

fn read_thumb(path: &Path) -> Option<Thumb> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 5];
    f.read_exact(&mut head).ok()?;
    if &head != MAGIC {
        return None;
    }
    let mut thumb: Thumb = Box::new([0; 1024]);
    let mut b = vec![0u8; THUMB_BYTES];
    f.read_exact(&mut b).ok()?;
    for (i, c) in b.chunks_exact(3).enumerate() {
        thumb[i] = pack([c[0], c[1], c[2]]);
    }
    Some(thumb)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let temp = path.with_extension("tmp");
    if std::fs::File::create(&temp).and_then(|mut f| f.write_all(bytes)).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

fn work(jobs: Receiver<Job>, replies: Sender<Reply>) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Index { generation, folder } => {
                for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                    let name = entry.file_name();
                    if let Some(region) = name.to_str().and_then(parse_name)
                        && let Some(thumb) = read_thumb(&entry.path())
                    {
                        let _ = replies.send(Reply::Thumb { generation, region, thumb });
                    }
                }
            }
            Job::Load { generation, region, path } => {
                let tiles = std::fs::read(&path).map(|b| decode(&b)).unwrap_or_default();
                let _ = replies.send(Reply::Loaded { generation, region, tiles });
            }
            Job::Save { path, bytes } => write_file(&path, &bytes),
        }
        let _ = replies.send(Reply::Done);
    }
}

impl Store {
    fn send(&mut self, job: Job) {
        if self.worker.is_none() {
            let (jobs, rx) = channel();
            let (tx, replies) = channel();
            let spawned = std::thread::Builder::new()
                .name("minimap-world-map".into())
                .spawn(move || work(rx, tx));
            if spawned.is_err() {
                return;
            }
            self.worker = Some(Worker { jobs, replies, pending: 0 });
        }
        if let Some(w) = &mut self.worker
            && w.jobs.send(job).is_ok()
        {
            w.pending += 1;
        }
    }

    /// Switches to another world or dimension folder: saves what is unsaved, then forgets it.
    pub fn open(&mut self, folder: PathBuf) {
        if self.folder.as_ref() == Some(&folder) {
            return;
        }
        self.flush();
        self.generation += 1;
        self.regions.clear();
        self.thumbs.clear();
        self.saved = None;
        self.folder = Some(folder.clone());
        let generation = self.generation;
        self.send(Job::Index { generation, folder });
    }

    /// Takes in what the worker has read. Call once per tick; never blocks.
    pub fn pump(&mut self) {
        let mut got = Vec::new();
        if let Some(w) = &mut self.worker {
            while let Ok(r) = w.replies.try_recv() {
                if matches!(r, Reply::Done) {
                    w.pending = w.pending.saturating_sub(1);
                } else {
                    got.push(r);
                }
            }
        }
        for r in got {
            match r {
                Reply::Thumb { generation, region, thumb } if generation == self.generation => {
                    // A thumbnail the game already drew into stays.
                    let t = self.thumbs.entry(region).or_insert_with(|| Box::new([0; 1024]));
                    for (mine, read) in t.iter_mut().zip(thumb.iter()) {
                        if *mine == 0 {
                            *mine = *read;
                        }
                    }
                }
                Reply::Loaded { generation, region, tiles } if generation == self.generation => {
                    if let Some(reg) = self.regions.get_mut(&region) {
                        for (i, t) in tiles {
                            if reg.tiles[i].is_none() {
                                reg.tiles[i] = Some(t);
                            }
                        }
                        reg.ready = true;
                    }
                }
                _ => {}
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.pending > 0)
    }

    pub fn tile(&self, c: (i32, i32)) -> Option<&Tile> {
        self.regions.get(&region_of(c))?.tiles[slot(c)].as_deref()
    }

    fn ensure(&mut self, r: (i32, i32)) {
        if self.regions.contains_key(&r) {
            return;
        }
        let Some(folder) = self.folder.clone() else {
            self.regions.insert(r, Region::new(true));
            return;
        };
        self.regions.insert(r, Region::new(false));
        let generation = self.generation;
        self.send(Job::Load { generation, region: r, path: region_file(&folder, r) });
    }

    /// Stores a freshly scanned chunk. True when it differs from what was there.
    pub fn put(&mut self, c: (i32, i32), tile: Box<Tile>) -> bool {
        let r = region_of(c);
        self.ensure(r);
        let thumb = tile.thumb();
        let Some(reg) = self.regions.get_mut(&r) else { return false };
        let changed = reg.tiles[slot(c)].as_deref() != Some(&*tile);
        if changed {
            reg.tiles[slot(c)] = Some(tile);
            reg.dirty = true;
            self.thumbs.entry(r).or_insert_with(|| Box::new([0; 1024]))[slot(c)] = thumb;
        }
        changed
    }

    /// The block's colour from a full region, else its chunk's thumbnail; 0 if unknown.
    pub fn colour(&self, x: i32, z: i32) -> u32 {
        let c = (x >> 4, z >> 4);
        match self.regions.get(&region_of(c)).and_then(|r| r.tiles[slot(c)].as_deref()) {
            Some(t) => t.colour(((z & 15) * 16 + (x & 15)) as usize),
            None => self.chunk_colour(c),
        }
    }

    pub fn chunk_colour(&self, c: (i32, i32)) -> u32 {
        self.thumbs.get(&region_of(c)).map_or(0, |t| t[slot(c)])
    }

    fn save(&mut self, r: (i32, i32)) {
        let Some(folder) = self.folder.clone() else { return };
        let Some(reg) = self.regions.get_mut(&r) else { return };
        if !reg.ready || !reg.dirty {
            return;
        }
        reg.dirty = false;
        let bytes = encode(&reg.tiles);
        self.send(Job::Save { path: region_file(&folder, r), bytes });
    }

    /// Saves every changed region that has finished loading.
    pub fn flush(&mut self) {
        let dirty: Vec<_> = self.regions.iter().filter(|(_, g)| g.dirty && g.ready).map(|(k, _)| *k).collect();
        for r in dirty {
            self.save(r);
        }
        self.saved = Some(Instant::now());
    }

    /// Keeps exactly the `wanted` regions in full (nearest first, at most MAX_REGIONS):
    /// loads the missing ones, saves and drops the rest. Also saves every 30 s.
    pub fn keep(&mut self, wanted: &[(i32, i32)]) {
        let wanted: HashSet<_> = wanted.iter().take(MAX_REGIONS).copied().collect();
        let drop: Vec<_> = self
            .regions
            .iter()
            .filter(|(k, g)| !wanted.contains(*k) && g.ready)
            .map(|(k, _)| *k)
            .collect();
        for r in drop {
            self.save(r);
            self.regions.remove(&r);
        }
        for r in &wanted {
            self.ensure(*r);
        }
        if self.saved.is_none_or(|t| t.elapsed() > SAVE_EVERY) {
            self.flush();
        }
    }

    pub fn full_regions(&self) -> usize {
        self.regions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("minimap-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn settle(s: &mut Store) {
        for _ in 0..500 {
            s.pump();
            if !s.busy() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("worker never finished");
    }

    fn tile(seed: u32) -> Box<Tile> {
        let mut t = Tile::new();
        for i in 0..256 {
            let v = (seed * 7919 + i as u32) & 0xff_ffff;
            t.set(i, [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        t
    }

    #[test]
    fn region_files_round_trip_and_read_back_lazily() {
        let dir = temp("rt");
        let mut s = Store::default();
        s.open(dir.clone());
        settle(&mut s);
        assert!(s.put((3, -2), tile(1)));
        assert!(!s.put((3, -2), tile(1)));
        s.put((40, 5), tile(2));
        settle(&mut s);
        s.flush();
        settle(&mut s);
        assert!(region_file(&dir, (0, -1)).exists() && region_file(&dir, (1, 0)).exists());

        let mut s = Store::default();
        s.open(dir.clone());
        settle(&mut s);
        assert_eq!(s.full_regions(), 0, "nothing is read in full until asked");
        assert_ne!(s.chunk_colour((3, -2)), 0, "the thumbnail comes from the index");
        assert!(s.tile((3, -2)).is_none());
        s.keep(&[(0, -1)]);
        settle(&mut s);
        assert!(s.tile((3, -2)) == Some(&*tile(1)));
        assert!(s.tile((40, 5)).is_none(), "regions not asked for stay on disk");
        assert_eq!(s.colour(3 * 16 + 1, -2 * 16), tile(1).colour(1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn far_regions_are_saved_then_dropped() {
        let dir = temp("drop");
        let mut s = Store::default();
        s.open(dir.clone());
        settle(&mut s);
        for r in 0..40 {
            s.put((r * 32, 0), tile(r as u32));
        }
        settle(&mut s);
        let near: Vec<_> = (0..3).map(|r| (r, 0)).collect();
        s.keep(&near);
        settle(&mut s);
        assert_eq!(s.full_regions(), 3);
        assert!(region_file(&dir, (39, 0)).exists(), "a dropped region was written first");
        assert_ne!(s.chunk_colour((39 * 32, 0)), 0, "its thumbnail stays");
        let many: Vec<_> = (0..40).map(|r| (r, 0)).collect();
        s.keep(&many);
        settle(&mut s);
        assert_eq!(s.full_regions(), MAX_REGIONS);
        assert!(s.tile((24 * 32, 0)) == Some(&*tile(24)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scans_made_while_a_region_loads_win_over_the_file() {
        let dir = temp("merge");
        let mut s = Store::default();
        s.open(dir.clone());
        s.put((1, 1), tile(5));
        s.put((2, 1), tile(6));
        settle(&mut s);
        s.flush();
        settle(&mut s);
        let mut s = Store::default();
        s.open(dir.clone());
        s.put((1, 1), tile(9));
        settle(&mut s);
        assert!(s.tile((1, 1)) == Some(&*tile(9)));
        assert!(s.tile((2, 1)) == Some(&*tile(6)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_files_are_dropped_and_colours_keep_their_order() {
        let mut v2 = b"WMAP2".to_vec();
        v2.extend_from_slice(&[0; THUMB_BYTES + 2 + 1280]);
        assert!(decode(&v2).is_empty(), "old saves are rebuilt, not read");
        let mut t = Tile::new();
        t.set(5, [0x40, 0x60, 0xff]);
        t.set(6, [0, 0, 0]);
        assert_eq!(t.colour(5), 0xff40_60ff, "red stays red, blue stays blue");
        assert_ne!(t.colour(6), 0, "black that was drawn still counts as seen");
        assert_eq!(t.colour(7), 0);
        let mut tiles: Vec<Option<Box<Tile>>> = (0..1024).map(|_| None).collect();
        tiles[33] = Some(t.clone());
        let back = decode(&encode(&tiles));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].0, 33);
        assert!(*back[0].1 == *t);
        assert_eq!(parse_name("r.-3.12.bin"), Some((-3, 12)));
        assert_eq!(parse_name("r.1.2.tmp"), None);
    }
}
