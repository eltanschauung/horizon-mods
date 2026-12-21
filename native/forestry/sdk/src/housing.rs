//! The Apiary and the Bee House (Forestry's `TileApiary`, `TileBeeHouse` and `BeekeepingLogic`):
//! a queen (or a princess and a drone) in, products and offspring out. The Apiary takes three
//! frames; the Bee House none, makes a quarter as much, never mutates and keeps its queens three
//! times as long.
//!
//! Slots: 0 the queen or princess, 1 the drone, 2 to 8 the products, 9 to 11 the Apiary's frames.
//! Where the housing stands (climate, weather, flowers) comes from `env.rs`.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Host, ItemStack,
    ModContainer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
};

use crate::bees::{bee_of, bee_stack};
use crate::env;
use crate::genetics::*;

pub const APIARY: &str = "forestry:apiary";
pub const BEE_HOUSE: &str = "forestry:bee_house";
pub const FRAME: &str = "forestry:frame_untreated";
/// The Untreated Frame's durability (`ItemHiveFrame(80, ...)`).
pub const FRAME_DURABILITY: u32 = 80;

pub const QUEEN: usize = 0;
pub const DRONE: usize = 1;
pub const PRODUCTS: std::ops::Range<usize> = 2..9;
pub const FRAMES: std::ops::Range<usize> = 9..12;

/// A slot, as the logic sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Empty,
    Bee(Kind, Bee, u32),
    /// An item id, its count and its damage.
    Item(String, u32, u32),
}

impl Slot {
    fn max_stack(&self) -> u32 {
        match self {
            Slot::Bee(kind, ..) => kind.max_stack(),
            Slot::Item(id, ..) if id == "minecraft:egg" => 16,
            Slot::Item(id, ..) if id == FRAME => 1,
            _ => 64,
        }
    }
}

/// What the housing keeps besides its slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Ticks into the queen's work cycle.
    pub throttle: u32,
    /// Ticks the princess and drone have been breeding.
    pub breeding: u32,
}

/// Puts one of `new` in the product slots: on a stack of the same, else in the first empty one.
fn put(slots: &mut [Slot], new: Slot) -> bool {
    for i in PRODUCTS {
        let fits = match (&slots[i], &new) {
            (Slot::Bee(k, b, n), Slot::Bee(k2, b2, _)) => k == k2 && b == b2 && *n < new.max_stack(),
            (Slot::Item(id, n, 0), Slot::Item(id2, _, 0)) => id == id2 && *n < new.max_stack(),
            _ => false,
        };
        if fits {
            match &mut slots[i] {
                Slot::Bee(.., n) | Slot::Item(_, n, _) => *n += 1,
                Slot::Empty => {}
            }
            return true;
        }
    }
    for i in PRODUCTS {
        if slots[i] == Slot::Empty {
            slots[i] = new;
            return true;
        }
    }
    false
}

/// Puts all of `items` in the product slots, or none of them.
fn put_all(slots: &mut [Slot], items: Vec<Slot>) -> bool {
    let mut trial = slots.to_vec();
    for item in items {
        if !put(&mut trial, item) {
            return false;
        }
    }
    slots.clone_from_slice(&trial);
    true
}

/// One tick of the housing: `BeekeepingLogic.doWork`.
pub fn tick(st: &mut State, slots: &mut [Slot], env: Option<&Env>, bee_house: bool, rng: &mut Rng) -> Status {
    match slots[QUEEN].clone() {
        Slot::Bee(Kind::Princess, princess, _) => {
            let Slot::Bee(Kind::Drone, drone, n) = slots[DRONE].clone() else {
                st.breeding = 0;
                return Status::NoDrone;
            };
            st.breeding += 1;
            if st.breeding < BREEDING {
                return Status::Breeding;
            }
            st.breeding = 0;
            slots[DRONE] = if n > 1 { Slot::Bee(Kind::Drone, drone.clone(), n - 1) } else { Slot::Empty };
            slots[QUEEN] = Slot::Bee(Kind::Queen, princess.mated(&drone.genome), 1);
            st.throttle = 0;
            Status::Working
        }
        Slot::Bee(Kind::Queen, mut queen, _) => {
            st.breeding = 0;
            let frames = if bee_house {
                0
            } else {
                FRAMES.filter(|&i| matches!(&slots.get(i), Some(Slot::Item(id, ..)) if id == FRAME)).count()
            };
            let mods = modifiers(bee_house, frames);
            let Some(env) = env else { return Status::Waiting };
            if queen.health == 0 {
                let kids = queen.offspring(mods.mutation, env, rng);
                if !put_all(slots, kids.into_iter().map(|(k, b)| Slot::Bee(k, b, 1)).collect()) {
                    return Status::NoSpace;
                }
                slots[QUEEN] = Slot::Empty;
                return Status::NoQueen;
            }
            if let Some(why) = can_work(&queen.genome, env) {
                return why;
            }
            st.throttle += 1;
            if st.throttle < WORK_CYCLE {
                return Status::Working;
            }
            let made = queen.produce(mods.production, jubilant(&queen.genome, env), rng);
            if !put_all(slots, made.into_iter().map(|id| Slot::Item(id.to_owned(), 1, 0)).collect()) {
                st.throttle = WORK_CYCLE;
                return Status::NoSpace;
            }
            st.throttle = 0;
            // The frames wear with each cycle.
            if !bee_house {
                for i in FRAMES {
                    if let Some(Slot::Item(id, _, damage)) = slots.get_mut(i)
                        && id == FRAME
                    {
                        *damage += 1;
                        if *damage >= FRAME_DURABILITY {
                            slots[i] = Slot::Empty;
                        }
                    }
                }
            }
            queen.age(mods.lifespan, rng);
            slots[QUEEN] = Slot::Bee(Kind::Queen, queen, 1);
            Status::Working
        }
        _ => {
            st.breeding = 0;
            Status::NoQueen
        }
    }
}

// ---- The game side ----

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

fn state_of(nbt: &Compound) -> State {
    State {
        throttle: int(nbt, "throttle").unwrap_or(0).clamp(0, i64::from(WORK_CYCLE)) as u32,
        breeding: int(nbt, "breeding").unwrap_or(0).clamp(0, i64::from(BREEDING)) as u32,
    }
}

fn write_state(nbt: &mut Compound, st: &State) {
    nbt.insert(key(nbt, "throttle"), Tag::Int(st.throttle as i32));
    nbt.insert(key(nbt, "breeding"), Tag::Int(st.breeding as i32));
}

fn slot_of(host: &dyn Host, stack: Option<&ItemStack>) -> Slot {
    let Some(stack) = stack else { return Slot::Empty };
    if let Some((kind, bee)) = bee_of(host, stack) {
        return Slot::Bee(kind, bee, stack.count());
    }
    Slot::Item(stack.item().id(host), stack.count(), stack.damage())
}

/// The stack for `slot`, built on `old` where that is the same thing (so its other components
/// stay).
fn stack_for(host: &dyn Host, slot: &Slot, old: Option<&ItemStack>) -> Option<ItemStack> {
    match slot {
        Slot::Empty => None,
        Slot::Bee(kind, bee, n) => {
            let mut s = match old {
                Some(o) if bee_of(host, o).as_ref().is_some_and(|(k, b)| k == kind && b == bee) => o.clone(),
                _ => bee_stack(host, *kind, bee, 1)?,
            };
            s.set_count(*n).ok()?;
            Some(s)
        }
        Slot::Item(id, n, damage) => {
            let mut s = match old {
                Some(o) if o.item().id(host) == *id => o.clone(),
                _ => crate::stack_of(host, id)?,
            };
            s.set_count(*n).ok()?;
            if *damage > 0 {
                s.set_damage(*damage);
            }
            Some(s)
        }
    }
}

pub fn container(bee_house: bool) -> ModContainer {
    let slots = if bee_house { 9 } else { 12 };
    let all: Vec<usize> = (0..9).collect();
    ModContainer { facing: None,
        slots,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: vec![QUEEN, DRONE],
        outputs: PRODUCTS.collect(),
        menu: Some(if bee_house { BEE_HOUSE } else { APIARY }.to_owned()),
    }
}

/// The screen's numbers: the queen's health and most (or the breeding's progress of 100), the
/// status, the temperature and the humidity (-1 not yet known).
fn data_of(slots: &[Slot], st: &State, status: Status, env: Option<&Env>) -> Vec<i32> {
    let (health, max) = match &slots[QUEEN] {
        Slot::Bee(Kind::Queen, q, _) => (q.health as i32, q.max_health as i32),
        Slot::Bee(Kind::Princess, ..) => (st.breeding as i32, BREEDING as i32),
        _ => (0, 0),
    };
    vec![health, max, status as i32, env.map_or(-1, |e| i32::from(e.temperature)), env.map_or(-1, |e| i32::from(e.humidity))]
}

static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x51_7CC1_B727_220A);

pub fn seed(pos: [i32; 3]) -> u64 {
    let n = SEED.fetch_add(0x9E37_79B9_7F4A_7C15, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    n ^ (pos[0] as u64).wrapping_mul(0x1F1F_1F1F) ^ (pos[1] as u64) << 40 ^ (pos[2] as u64).wrapping_mul(0x3C6E_F372) ^ u64::from(t)
}

/// A right-click on a housing opens its screen, unless the player sneaks with something in hand
/// (to place it). `None` when it is not a housing.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let block = level.block(host, click.pos)?.id(host);
    if block != APIARY && block != BEE_HOUSE {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        let entity = host.block_entity(level, click.pos)?;
        let _ = player.open_menu(host, entity);
    }
    Some(())
}

pub struct HousePart {
    pub bee_house: bool,
}

impl HousePart {
    fn block(&self) -> &'static str {
        if self.bee_house { BEE_HOUSE } else { APIARY }
    }
}

#[mod_api::horizon_part]
impl BlockPart for HousePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for HousePart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == self.block() {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let host: &dyn Host = host;
        let n = if self.bee_house { 9 } else { 12 };
        let stacks: Vec<Option<ItemStack>> = (0..n).map(|i| event.entity.items.get(i).cloned().flatten()).collect();
        let slots: Vec<Slot> = stacks.iter().map(|s| slot_of(host, s.as_ref())).collect();
        let pos = event.pos;
        // Tell the look-around what to look for: the queen's flowers in her territory.
        let wants = match &slots[QUEEN] {
            Slot::Bee(Kind::Queen, q, _) => {
                Some((q.genome.flowers(), q.genome.active(C_TERRITORY), q.genome.species().hermit || q.genome.secondary_species().hermit))
            }
            _ => None,
        };
        env::want(pos, wants.map(|(f, t, _)| (f, t)), wants.is_some_and(|w| w.2));
        let found = env::get(pos);
        let before = state_of(&event.entity.nbt);
        let mut st = before;
        let mut now = slots.clone();
        let mut rng = Rng::new(seed(pos));
        let status = tick(&mut st, &mut now, found.as_ref(), self.bee_house, &mut rng);
        let data = data_of(&now, &st, status, found.as_ref());
        if now == slots && st == before && event.entity.data == data {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let entity = &mut *event.entity;
        if entity.items.len() < n {
            entity.items.resize(n, None);
        }
        for i in 0..n {
            if now[i] != slots[i] {
                entity.items[i] = stack_for(host, &now[i], stacks[i].as_ref());
            }
        }
        write_state(&mut entity.nbt, &st);
        entity.data = data;
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != self.block() {
            return None;
        }
        // Forestry's apiary screen: the queen and drone at the left, the products in a ring.
        let mut slots = vec![
            Some([29.0, 39.0]),
            Some([29.0, 65.0]),
            Some([116.0, 52.0]),
            Some([137.0, 39.0]),
            Some([137.0, 65.0]),
            Some([116.0, 78.0]),
            Some([95.0, 65.0]),
            Some([95.0, 39.0]),
            Some([116.0, 26.0]),
        ];
        if !self.bee_house {
            slots.extend([Some([66.0, 23.0]), Some([66.0, 52.0]), Some([66.0, 81.0])]);
        }
        Some(Screen { armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
            width: 176.0,
            height: 190.0,
            slots: slots.into_iter().map(|s| s.map(|position| mod_api::ScreenSlot { position, no_item_icon: None })).collect(),
            inventory_x: 8.0,
            inventory_y: 108.0,
            own_labels: false,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != self.block() {
            return;
        }
        let [x, y] = event.origin;
        let data = event.data;
        let draw = &mut *event.draw;
        draw.sprite("forestry:gui/apiary", [0.0, 0.0, 176.0, 190.0], [x, y, 176.0, 190.0], None);
        if self.bee_house {
            // The Bee House has no frames: their slots are painted over.
            for fy in [23.0, 52.0, 81.0] {
                draw.fill([x + 65.0, y + fy - 1.0, 18.0, 18.0], 0xFF8B_8B8B);
            }
        }
        let get = |i: usize| data.get(i).copied().unwrap_or(0);
        let (health, max) = (get(0), get(1));
        if max > 0 && health > 0 {
            let ratio = health as f32 / max as f32;
            let h = (45.0 * ratio).ceil().min(45.0);
            // Forestry's health strips, red to green.
            let strip = match ratio {
                r if r > 0.8 => 192.0,
                r if r > 0.6 => 188.0,
                r if r > 0.4 => 184.0,
                r if r > 0.2 => 180.0,
                _ => 176.0,
            };
            draw.sprite("forestry:gui/apiary", [strip, 45.0 - h, 4.0, h], [x + 20.0, y + 37.0 + 45.0 - h, 4.0, h], None);
        }
        let status = Status::from_code(get(2));
        let colour = match status {
            Status::Working | Status::Breeding => 0xFF40_7040,
            Status::NoQueen | Status::Waiting => 0xFF40_4040,
            _ => 0xFFA0_3030,
        };
        let text = status.text();
        let w = draw.text_width(text);
        draw.text(text, [x + 168.0 - w, y + 6.0], colour, false);
        let (t, h) = (get(3), get(4));
        if t >= 0 && h >= 0 {
            let climate = format!(
                "{} / {}",
                TEMPERATURES.get(t as usize).copied().unwrap_or("?"),
                HUMIDITIES.get(h as usize).copied().unwrap_or("?")
            );
            let w = draw.text_width(&climate);
            draw.text(&climate, [x + 168.0 - w, y + 97.0], 0xFF40_4040, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(uid: &str) -> usize {
        species_index(uid).unwrap()
    }

    fn fair() -> Env {
        Env { temperature: 3, humidity: 1, day: true, sky: true, alone: true, flowers: Some((0, 0, true)), date: (6, 1), ..Env::default() }
    }

    fn empty(n: usize) -> Vec<Slot> {
        vec![Slot::Empty; n]
    }

    #[test]
    fn a_princess_and_drone_become_a_queen_in_100_ticks() {
        let mut slots = empty(12);
        slots[QUEEN] = Slot::Bee(Kind::Princess, Bee::of_species(s("forest")), 1);
        let mut st = State::default();
        let mut rng = Rng::new(1);
        assert_eq!(tick(&mut st, &mut slots, Some(&fair()), false, &mut rng), Status::NoDrone);
        slots[DRONE] = Slot::Bee(Kind::Drone, Bee::of_species(s("meadows")), 2);
        for _ in 0..BREEDING - 1 {
            assert_eq!(tick(&mut st, &mut slots, None, false, &mut rng), Status::Breeding);
        }
        tick(&mut st, &mut slots, None, false, &mut rng);
        let Slot::Bee(Kind::Queen, queen, 1) = &slots[QUEEN] else { panic!("{:?}", slots[QUEEN]) };
        assert_eq!(queen.mate, Some(Genome::of_species(s("meadows"))));
        assert!(matches!(&slots[DRONE], Slot::Bee(Kind::Drone, _, 1)));
    }

    #[test]
    fn a_queen_works_produces_ages_and_leaves_offspring() {
        let mut slots = empty(12);
        let queen = Bee::of_species(s("forest")).mated(&Genome::of_species(s("forest")));
        slots[QUEEN] = Slot::Bee(Kind::Queen, queen, 1);
        for i in FRAMES {
            slots[i] = Slot::Item(FRAME.into(), 1, 0);
        }
        let mut st = State::default();
        let mut rng = Rng::new(2);
        // Not until the look-around has been.
        assert_eq!(tick(&mut st, &mut slots, None, false, &mut rng), Status::Waiting);
        let env = fair();
        let mut ticks = 0;
        while matches!(slots[QUEEN], Slot::Bee(Kind::Queen, ..)) {
            tick(&mut st, &mut slots, Some(&env), false, &mut rng);
            ticks += 1;
            assert!(ticks < 100_000);
        }
        // 20 cycles of 550 ticks, and one more to leave her children.
        assert_eq!(ticks, 20 * WORK_CYCLE + 1);
        let princesses = slots.iter().filter(|x| matches!(x, Slot::Bee(Kind::Princess, ..))).count();
        let drones: u32 = slots.iter().map(|x| if let Slot::Bee(Kind::Drone, _, n) = x { *n } else { 0 }).sum();
        assert_eq!((princesses, drones), (1, 3));
        // The frames wore by 20.
        assert!(matches!(&slots[9], Slot::Item(_, 1, 20)));
    }

    #[test]
    fn a_queen_waits_for_room() {
        // A dying queen keeps her place until her children fit.
        let mut slots = empty(9);
        let mut queen = Bee::of_species(s("forest")).mated(&Genome::of_species(s("forest")));
        queen.health = 0;
        slots[QUEEN] = Slot::Bee(Kind::Queen, queen, 1);
        for i in PRODUCTS {
            slots[i] = Slot::Item("minecraft:stone".into(), 64, 0);
        }
        let mut st = State::default();
        let mut rng = Rng::new(3);
        assert_eq!(tick(&mut st, &mut slots, Some(&fair()), true, &mut rng), Status::NoSpace);
        assert!(matches!(slots[QUEEN], Slot::Bee(Kind::Queen, ..)));
        for i in 2..6 {
            slots[i] = Slot::Empty;
        }
        assert_eq!(tick(&mut st, &mut slots, Some(&fair()), true, &mut rng), Status::NoQueen);
        assert_eq!(slots[QUEEN], Slot::Empty);
    }

    #[test]
    fn products_stack_and_bees_stack_only_with_the_same() {
        let mut slots = empty(9);
        assert!(put(&mut slots, Slot::Item("forestry:honey_comb".into(), 1, 0)));
        assert!(put(&mut slots, Slot::Item("forestry:honey_comb".into(), 1, 0)));
        assert_eq!(slots[2], Slot::Item("forestry:honey_comb".into(), 2, 0));
        let a = Bee::of_species(s("forest"));
        let b = Bee::of_species(s("meadows"));
        put(&mut slots, Slot::Bee(Kind::Drone, a.clone(), 1));
        put(&mut slots, Slot::Bee(Kind::Drone, a.clone(), 1));
        put(&mut slots, Slot::Bee(Kind::Drone, b, 1));
        put(&mut slots, Slot::Bee(Kind::Princess, a.clone(), 1));
        put(&mut slots, Slot::Bee(Kind::Princess, a, 1));
        assert!(matches!(slots[3], Slot::Bee(Kind::Drone, _, 2)));
        assert!(matches!(slots[4], Slot::Bee(Kind::Drone, _, 1)));
        assert!(matches!(slots[5], Slot::Bee(Kind::Princess, _, 1)));
        assert!(matches!(slots[6], Slot::Bee(Kind::Princess, _, 1)));
    }
}
