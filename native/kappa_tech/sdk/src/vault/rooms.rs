//! The vault's ground: Vault Hunters 3's own rooms and tunnels (Iskall85's, used with
//! permission), packed by `tools/vault_data.py`, and the chunk generator that lays them out.
//!
//! A vault is a grid of 47-block rooms a tunnel (47 blocks more) apart, in a circle, a square or
//! a diamond, with the start room before its first one, as Vault Hunters lays them out. The level's
//! id says which vault it is (`kappa_tech:vaults/<number>_<theme>_<shape>_<salt>`), so any
//! worker builds any of its chunks alone. Round the rooms is bedrock.
//!
//! The packed rooms hold numbers of template blocks; a theme turns each into one of its blocks by
//! weight, as a Vault Hunters palette does.

use std::sync::{LazyLock, OnceLock};

use mod_api::{BlockKey, BlockState, ChunkAccess, ChunkGenerator, Registrar};

/// A room's side, and so a tunnel's length.
pub const ROOM: i32 = 47;
/// From one room to the next.
const PITCH: i32 = ROOM * 2;
/// The rooms' lowest layer; the layers under and over them are bedrock.
const ROOM_Y: i32 = 1;
const TOP: i32 = ROOM_Y + ROOM;
pub const HEIGHT: i32 = 64;
/// Where a tunnel and the start room sit against a room, so their openings meet.
const TUNNEL_SIDE: i32 = 18;
const TUNNEL_UP: i32 = 18;
const START_SIDE: i32 = 13;
const START_UP: i32 = 13;
const START: i32 = 21;
/// The start room's first z: its open side meets the first tunnel's far end.
const START_Z: i32 = -ROOM - START;
/// Where players arrive: in the start room, looking down the tunnel.
pub const SPAWN: [f64; 3] = [23.5, (ROOM_Y + START_UP + 7) as f64, (START_Z + 6) as f64 + 0.5];
/// Past this z a player has left the start room.
pub const START_END_Z: f64 = -(ROOM as f64);

/// What an objective's marker is in the packed states.
const MARKER: &str = "@obelisk";
pub const OBELISK: &str = "kappa_tech:vault_obelisk";
pub const PREFIX: &str = "kappa_tech:vaults/";

/// The themes, in the packed order, with their names and whether they are the Nether's or End's.
pub const THEMES: [(&str, Mobs); 14] = [
    ("Cave", Mobs::Cave),
    ("Deepslate Cave", Mobs::Cave),
    ("Lush Cave", Mobs::Cave),
    ("Ice", Mobs::Ice),
    ("Desert", Mobs::Desert),
    ("Mesa", Mobs::Desert),
    ("Mushroom", Mobs::Cave),
    ("Crimson Nether", Mobs::Nether),
    ("Warped Nether", Mobs::Nether),
    ("Soul Nether", Mobs::Nether),
    ("Void", Mobs::End),
    ("Haunted", Mobs::Haunted),
    ("Autumn", Mobs::Forest),
    ("Spring", Mobs::Forest),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mobs {
    Cave,
    Ice,
    Desert,
    Nether,
    End,
    Haunted,
    Forest,
}

pub struct Piece {
    pub name: String,
    pub size: [i32; 3],
    packed: &'static [u8],
    cells: OnceLock<Cells>,
}

/// A piece's template blocks, x then z then y, and where its objectives can stand.
pub struct Cells {
    blocks: Vec<u16>,
    markers: Vec<u32>,
}

pub struct Data {
    pub pieces: Vec<Piece>,
    /// The first tunnel and the first room in `pieces`; the start room is the first of all.
    tunnels: std::ops::Range<usize>,
    rooms: std::ops::Range<usize>,
    /// Final states by number, and what each becomes a quarter turn on.
    pub states: Vec<&'static str>,
    turned: Vec<u16>,
    /// Weighted states, and each theme's row of them for each template.
    choices: Vec<Vec<(u32, u16)>>,
    themes: Vec<Vec<u16>>,
    marker: u16,
}

fn varint(bytes: &[u8], at: &mut usize) -> usize {
    let (mut value, mut shift) = (0usize, 0);
    while let Some(&b) = bytes.get(*at) {
        *at += 1;
        value |= usize::from(b & 127) << shift;
        shift += 7;
        if b < 128 {
            break;
        }
    }
    value
}

impl Data {
    fn load() -> Self {
        let rooms: &'static [u8] = include_bytes!("rooms.bin");
        let mut at = 0;
        let count = varint(rooms, &mut at);
        let heads: Vec<(String, [i32; 3], usize)> = (0..count)
            .map(|_| {
                let n = varint(rooms, &mut at);
                let name = String::from_utf8_lossy(&rooms[at..at + n]).into_owned();
                at += n;
                let size = std::array::from_fn(|_| varint(rooms, &mut at) as i32);
                (name, size, varint(rooms, &mut at))
            })
            .collect();
        let pieces: Vec<Piece> = heads
            .into_iter()
            .map(|(name, size, len)| {
                let packed = &rooms[at..at + len];
                at += len;
                Piece { name, size, packed, cells: OnceLock::new() }
            })
            .collect();
        let first_room = pieces.iter().skip(1).position(|p| p.name != "tunnel").map_or(pieces.len(), |i| i + 1);
        let (mut states, mut turned) = (Vec::new(), Vec::new());
        for line in include_str!("states.txt").lines() {
            let (state, next) = line.split_once('\t').unwrap_or((line, "0"));
            states.push(state);
            turned.push(next.parse().unwrap_or(0));
        }
        let bytes: &[u8] = include_bytes!("themes.bin");
        let mut at = 0;
        let choices: Vec<Vec<(u32, u16)>> = (0..varint(bytes, &mut at))
            .map(|_| {
                // Kept as running totals, to pick by one comparison each.
                let mut total = 0;
                (0..varint(bytes, &mut at))
                    .map(|_| {
                        total += varint(bytes, &mut at) as u32;
                        (total, varint(bytes, &mut at) as u16)
                    })
                    .collect()
            })
            .collect();
        let templates = varint(bytes, &mut at);
        let themes = THEMES.iter().map(|_| (0..templates).map(|_| varint(bytes, &mut at) as u16).collect()).collect();
        let marker = states.iter().position(|s| *s == MARKER).unwrap_or(usize::from(u16::MAX)) as u16;
        Self { tunnels: 1..first_room, rooms: first_room..pieces.len(), pieces, states, turned, choices, themes, marker }
    }

    pub fn cells(&self, piece: usize) -> &Cells {
        let p = &self.pieces[piece];
        p.cells.get_or_init(|| {
            let size = p.size.iter().product::<i32>() as usize;
            let mut blocks = Vec::with_capacity(size);
            let mut at = 0;
            while blocks.len() < size && at < p.packed.len() {
                let block = varint(p.packed, &mut at) as u16;
                let run = varint(p.packed, &mut at).min(size - blocks.len());
                blocks.resize(blocks.len() + run, block);
            }
            blocks.resize(size, 0);
            let marks: Vec<bool> = self.themes[0]
                .iter()
                .map(|c| self.choices[usize::from(*c)].iter().any(|(_, s)| *s == self.marker))
                .collect();
            let markers = blocks.iter().enumerate().filter(|(_, b)| marks[usize::from(**b)]).map(|(i, _)| i as u32).collect();
            Cells { blocks, markers }
        })
    }

    /// The state template `block` becomes under `theme` for the roll `hash`.
    fn choose(&self, theme: usize, block: u16, hash: u64) -> u16 {
        let choice = &self.choices[usize::from(self.themes[theme][usize::from(block)])];
        let total = choice.last().map_or(1, |c| c.0).max(1);
        let roll = (hash % u64::from(total)) as u32;
        choice.iter().find(|c| roll < c.0).map_or(0, |c| c.1)
    }
}

pub static DATA: LazyLock<Data> = LazyLock::new(Data::load);

pub fn mix(mut h: u64, v: u64) -> u64 {
    h ^= v.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(h << 6).wrapping_add(h >> 2);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

pub fn mix_at(h: u64, pos: [i32; 3]) -> u64 {
    pos.iter().fold(h, |h, v| mix(h, *v as u32 as u64))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Circle,
    Square,
    Diamond,
}

/// A vault: what its level's id says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vault {
    pub number: u32,
    pub theme: usize,
    pub shape: Shape,
    pub radius: i32,
    pub salt: u32,
}

/// What stands at a column of the vault: a piece, turned, and the column's place in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub piece: usize,
    turns: u8,
    x: i32,
    z: i32,
    /// The piece's lowest layer.
    y: i32,
    /// The marker to turn into this room's obelisk.
    obelisk: Option<u32>,
}

impl Vault {
    /// A vault for `level` (the vaults its opener has won), all of it chosen by `roll`. Its
    /// rooms reach 4 out from the middle, and one further at level 20 and at 50.
    pub fn new(number: u32, level: u32, roll: u64) -> Self {
        Self {
            number,
            theme: (mix(roll, 1) % THEMES.len() as u64) as usize,
            shape: [Shape::Circle, Shape::Square, Shape::Diamond][(mix(roll, 2) % 3) as usize],
            radius: 4 + i32::from(level >= 20) + i32::from(level >= 50),
            salt: mix(roll, 3) as u32,
        }
    }

    pub fn id(&self) -> String {
        let shape = ['c', 's', 'd'][self.shape as usize];
        format!("{PREFIX}{}_{}_{shape}{}_{:x}", self.number, self.theme, self.radius, self.salt)
    }

    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix(PREFIX)?.split('_');
        let number = parts.next()?.parse().ok()?;
        let theme = parts.next()?.parse().ok().filter(|t| *t < THEMES.len())?;
        let shape = parts.next()?;
        let radius = shape.get(1..)?.parse().ok()?;
        let shape = match shape.get(..1)? {
            "c" => Shape::Circle,
            "s" => Shape::Square,
            "d" => Shape::Diamond,
            _ => return None,
        };
        let salt = u32::from_str_radix(parts.next()?, 16).ok()?;
        parts.next().is_none().then_some(Self { number, theme, shape, radius, salt })
    }

    /// Whether there is a room at `(x, z)` of the grid. The first room is (0, 0), at the vault's
    /// edge; its middle is `radius` rooms on.
    pub fn has_room(&self, x: i32, z: i32) -> bool {
        let (r, x, z) = (self.radius, x.abs(), (z - self.radius).abs());
        match self.shape {
            Shape::Circle => x * x + z * z <= r * r,
            Shape::Square => x <= r && z <= r,
            Shape::Diamond => x + z <= r,
        }
    }

    fn rooms(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let r = self.radius;
        (0..=2 * r).flat_map(move |z| (-r..=r).map(move |x| (x, z))).filter(|(x, z)| self.has_room(*x, *z))
    }

    /// Whether the room at `(x, z)` has an obelisk: about one in four, never the first.
    fn has_obelisk(&self, x: i32, z: i32) -> bool {
        // A fixed pattern over the grid, shifted by the salt, so no vault is short of them.
        (x, z) != (0, 0) && (x + 2 * z + (self.salt % 4) as i32).rem_euclid(4) == 0
    }

    /// The column `(x, z)` of the level.
    pub fn at(&self, x: i32, z: i32) -> Option<Spot> {
        let data = &*DATA;
        let salt = u64::from(self.salt);
        if (START_Z..-ROOM).contains(&z) {
            let x = x - START_SIDE;
            return (0..START).contains(&x).then_some(Spot { piece: 0, turns: 0, x, z: z - START_Z, y: ROOM_Y + START_UP, obelisk: None });
        }
        let tunnel = |along_x: bool, cell: [i32; 3], side: i32, along: i32| {
            let side = side - TUNNEL_SIDE;
            let piece = data.tunnels.start + (mix_at(salt, cell) % data.tunnels.len() as u64) as usize;
            let width = data.pieces[piece].size[0];
            // Turned once, what ran along z runs along x.
            (0..width).contains(&side).then_some(Spot {
                piece,
                turns: u8::from(along_x),
                x: if along_x { along } else { side },
                z: if along_x { side } else { along },
                y: ROOM_Y + TUNNEL_UP,
                obelisk: None,
            })
        };
        let (gx, gz) = (x.div_euclid(PITCH), z.div_euclid(PITCH));
        let (rx, rz) = (x.rem_euclid(PITCH), z.rem_euclid(PITCH));
        match (rx < ROOM, rz < ROOM) {
            (true, true) if self.has_room(gx, gz) => {
                let hash = mix_at(salt, [gx, 7, gz]);
                let piece = data.rooms.start + (hash % data.rooms.len() as u64) as usize;
                let obelisk = self.has_obelisk(gx, gz).then(|| {
                    let markers = &data.cells(piece).markers;
                    markers.get((mix(hash, 5) % markers.len().max(1) as u64) as usize).copied()
                });
                Some(Spot { piece, turns: ((hash >> 32) % 4) as u8, x: rx, z: rz, y: ROOM_Y, obelisk: obelisk.flatten() })
            }
            (false, true) if self.has_room(gx, gz) && self.has_room(gx + 1, gz) => tunnel(true, [gx, 1, gz], rz, rx - ROOM),
            // The first tunnel comes from the start room.
            (true, false) if self.has_room(gx, gz + 1) && (self.has_room(gx, gz) || (gx, gz) == (0, -1)) => {
                tunnel(false, [gx, 2, gz], rx, rz - ROOM)
            }
            _ => None,
        }
    }
}

impl Spot {
    /// The cells of the piece over this column, from its lowest up.
    fn column(&self) -> (usize, usize, usize) {
        let size = DATA.pieces[self.piece].size;
        let (mut x, mut z) = (self.x, self.z);
        // Turned back: a quarter turn took the piece's (x, z) to (depth - 1 - z, x).
        let turns = self.turns % 4;
        for turn in 0..turns {
            // Before its last turn the piece was as deep as it is wide now, and so on back.
            let depth = if (turns - turn) % 2 == 1 { size[2] } else { size[0] };
            (x, z) = (z, depth - 1 - x);
        }
        ((z * size[0] + x) as usize, (size[0] * size[2]) as usize, size[1] as usize)
    }
}

/// The state number at each height of a column, bedrock (number 1) round the pieces.
pub fn column(vault: &Vault, x: i32, z: i32, mut put: impl FnMut(i32, u16)) {
    const AIR: u16 = 0;
    const BEDROCK: u16 = 1;
    let data = &*DATA;
    let Some(spot) = vault.at(x, z) else {
        for y in 0..=TOP {
            put(y, BEDROCK);
        }
        return;
    };
    let cells = data.cells(spot.piece);
    let (first, layer, tall) = spot.column();
    let salt = u64::from(vault.salt);
    for y in 0..=TOP {
        let up = y - spot.y;
        if up < 0 || up as usize >= tall {
            put(y, BEDROCK);
            continue;
        }
        let cell = first + up as usize * layer;
        let mut state = data.choose(vault.theme, cells.blocks[cell], mix_at(salt, [x, y, z]));
        if state == data.marker && spot.obelisk != Some(cell as u32) {
            state = AIR;
        }
        for _ in 0..spot.turns {
            state = data.turned[usize::from(state)];
        }
        if state != AIR {
            put(y, state);
        }
    }
}

/// `kappa_tech:vault`: the vaults' chunk generator.
pub struct Generator {
    /// Each state's block and its properties.
    states: Vec<(BlockKey, Vec<(&'static str, &'static str)>)>,
}

/// A state's block and its properties.
pub fn split(state: &'static str) -> (&'static str, Vec<(&'static str, &'static str)>) {
    if state == MARKER {
        return (OBELISK, vec![("lit", "false")]);
    }
    let (block, properties) = state.split_once('[').unwrap_or((state, ""));
    (block, properties.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect())
}

impl Generator {
    pub fn new(r: &mut dyn Registrar) -> Self {
        let mut keys = std::collections::HashMap::new();
        let states = DATA
            .states
            .iter()
            .map(|s| {
                let (block, properties) = split(s);
                let key = keys.entry(block).or_insert_with(|| r.block_key(block)).clone();
                (key, properties)
            })
            .collect();
        Self { states }
    }
}

impl ChunkGenerator for Generator {
    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        // Only a vault's own level has ground; the registered one they take their type from is bare.
        let Some(vault) = Vault::parse(chunk.level()) else { return };
        let (cx, cz) = (chunk.pos().x * 16, chunk.pos().z * 16);
        let mut known: Vec<Option<BlockState>> = vec![None; self.states.len()];
        for x in cx..cx + 16 {
            for z in cz..cz + 16 {
                column(&vault, x, z, |y, state| {
                    let state = *known[usize::from(state)].get_or_insert_with(|| {
                        let (key, properties) = &self.states[usize::from(state)];
                        if properties.is_empty() { chunk.state(key.clone()) } else { chunk.state_with(key.clone(), properties) }
                    });
                    chunk.set_block([x, y, z], state);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(vault: &Vault, at: [i32; 3]) -> &'static str {
        let mut found = 0;
        column(vault, at[0], at[2], |y, s| {
            if y == at[1] {
                found = s;
            }
        });
        DATA.states[usize::from(found)]
    }

    fn vaults() -> Vec<Vault> {
        (0..12u64).map(|i| Vault::new(i as u32, (i * 7) as u32, mix(99, i))).collect()
    }

    #[test]
    fn the_packed_rooms_are_whole() {
        let d = &*DATA;
        assert_eq!(d.pieces[0].size, [21, 21, 21]);
        assert_eq!(d.tunnels.len(), 6);
        assert!(d.rooms.len() >= 72, "{}", d.rooms.len());
        assert_eq!((d.states[0], d.states[1]), ("minecraft:air", "minecraft:bedrock"));
        assert!(d.pieces[d.tunnels.clone()].iter().all(|p| p.size == [11, 11, 47]));
        assert!(d.pieces[d.rooms.clone()].iter().all(|p| p.size == [47, 47, 47]));
        for t in &d.themes {
            assert!(t.iter().all(|c| usize::from(*c) < d.choices.len()));
        }
        assert!(d.choices.iter().flatten().all(|(_, s)| usize::from(*s) < d.states.len()));
        // Four quarter turns bring every state back.
        for s in 0..d.states.len() {
            let round = (0..4).fold(s, |s, _| usize::from(d.turned[s]));
            assert_eq!(d.states[round], d.states[s]);
            // And a turn never grows an arm: a fence keeps as many sides as it had.
            let arms = |s: &str| s.matches("=true").count();
            assert_eq!(arms(d.states[usize::from(d.turned[s])]), arms(d.states[s]), "{}", d.states[s]);
        }
    }

    #[test]
    fn a_vault_is_read_back_from_its_id() {
        for v in vaults() {
            assert_eq!(Vault::parse(&v.id()), Some(v));
            assert!(v.id()[PREFIX.len()..].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        }
        for bad in ["kappa_tech:vault", "kappa_tech:vaults/1", "kappa_tech:vaults/1_99_c4_0", "minecraft:overworld"] {
            assert_eq!(Vault::parse(bad), None);
        }
    }

    #[test]
    fn players_arrive_on_the_floor_by_the_portal() {
        for v in vaults() {
            let [x, y, z] = SPAWN.map(|c| c.floor() as i32);
            assert_eq!(state(&v, [x, y, z]), "minecraft:air");
            assert_eq!(state(&v, [x, y + 1, z]), "minecraft:air");
            assert_ne!(state(&v, [x, y - 1, z]), "minecraft:air");
            let portal = (START_Z..z).find(|z| state(&v, [x, y + 1, *z]).starts_with("kappa_tech:vault_portal"));
            assert!(portal.is_some(), "no way home");
        }
    }

    /// Walks (stepping up or down a few blocks, as over stairs and rubble) from the start room and
    /// checks the first rooms' doorways are open: a body fits through where each tunnel meets a room.
    #[test]
    fn the_tunnels_meet_the_rooms() {
        let open = |v: &Vault, x: i32, z: i32| {
            // Two blocks of air over a floor, somewhere in the doorway's height.
            let mut solid = [true; HEIGHT as usize];
            solid.iter_mut().for_each(|s| *s = false);
            column(v, x, z, |y, _| solid[y as usize] = true);
            (19..30).any(|y| solid[y - 1] && !solid[y] && !solid[y + 1])
        };
        for v in vaults() {
            // The start room into the first tunnel, and that into the first room.
            for z in [START_Z + START - 1, -ROOM, -1, 0] {
                assert!((22..=24).any(|x| open(&v, x, z)), "{v:?} at z {z}");
            }
            for (x, z) in v.rooms() {
                let (x0, z0) = (x * PITCH, z * PITCH);
                if v.has_room(x + 1, z) {
                    for at in [x0 + ROOM - 1, x0 + ROOM, x0 + PITCH - 1, x0 + PITCH] {
                        assert!((z0 + 20..=z0 + 26).any(|z| open(&v, at, z)), "{v:?} room {x} {z} at x {at}");
                    }
                }
                if v.has_room(x, z + 1) {
                    for at in [z0 + ROOM - 1, z0 + ROOM, z0 + PITCH - 1, z0 + PITCH] {
                        assert!((x0 + 20..=x0 + 26).any(|x| open(&v, x, at)), "{v:?} room {x} {z} at z {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_vault_has_its_obelisks_and_chests() {
        for v in vaults() {
            let rooms: Vec<(i32, i32)> = v.rooms().filter(|(x, z)| v.has_obelisk(*x, *z)).collect();
            assert!(rooms.len() >= 6, "{v:?}: {}", rooms.len());
            let mut found = 0;
            let mut chests = 0;
            for (x, z) in rooms.iter().take(3) {
                let mut here = 0;
                for bx in x * PITCH..x * PITCH + ROOM {
                    for bz in z * PITCH..z * PITCH + ROOM {
                        column(&v, bx, bz, |_, s| {
                            let s = DATA.states[usize::from(s)];
                            here += usize::from(s == MARKER);
                            chests += usize::from(s.contains("_vault_chest"));
                        });
                    }
                }
                assert!(here <= 1);
                found += here;
            }
            assert_eq!(found, 3, "{v:?}");
            assert!(chests > 10, "{v:?}: {chests}");
        }
    }

    #[test]
    fn states_are_split_into_block_and_properties() {
        assert_eq!(split("minecraft:stone"), ("minecraft:stone", vec![]));
        assert_eq!(split("minecraft:oak_log[axis=x]"), ("minecraft:oak_log", vec![("axis", "x")]));
        assert_eq!(split(MARKER).0, OBELISK);
    }
}
