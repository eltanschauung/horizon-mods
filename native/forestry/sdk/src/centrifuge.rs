//! The Centrifuge (Forestry's `MachineCentrifuge`): a comb in, its wax, drops and the rest out,
//! each by its chance (Forestry's `RecipeManager` entries for the combs it ships). Forestry's
//! centrifuge ran on engines' power; this one takes FE (20 a tick, 100 ticks a comb) or a crank:
//! a sneaking right-click with an empty hand turns it a fifth of the way.
//!
//! Slots: 0 the input, 1 to 9 the products.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Host, ItemStack,
    ModContainer, ModEnergyBuffer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
};

use crate::genetics::{Rng, int};

pub const CENTRIFUGE: &str = "forestry:centrifuge";
pub const CAPACITY: u32 = 2_000;
pub const USAGE: u32 = 20;
/// Ticks of work per unit of Forestry's recipe time (20 for a comb: 100 ticks).
pub const TICKS_PER_TIME: u32 = 5;
/// What a turn of the crank does.
pub const CRANK: u32 = 20;
const SLOTS: usize = 10;

pub struct Recipe {
    pub input: &'static str,
    /// Forestry's time.
    pub time: u32,
    /// Item, count and chance.
    pub outputs: &'static [(&'static str, u32, f32)],
}

const WAX: &str = "forestry:beeswax";
const DROP: &str = "forestry:honey_drop";

/// Forestry 4.2's centrifuge recipes for the combs (`PluginApiculture.registerRecipes`).
pub const RECIPES: &[Recipe] = &[
    Recipe { input: "forestry:honey_comb", time: 20, outputs: &[(WAX, 1, 1.0), (DROP, 1, 0.9)] },
    Recipe { input: "forestry:cocoa_comb", time: 20, outputs: &[(WAX, 1, 1.0), ("minecraft:cocoa_beans", 1, 0.5)] },
    Recipe {
        input: "forestry:simmering_comb",
        time: 20,
        outputs: &[("forestry:refractory_wax", 1, 1.0), ("forestry:phosphor", 2, 0.7)],
    },
    Recipe { input: "forestry:stringy_comb", time: 20, outputs: &[("forestry:propolis", 1, 1.0), (DROP, 1, 0.4)] },
    Recipe { input: "forestry:dripping_comb", time: 20, outputs: &[("forestry:honeydew", 1, 1.0), (DROP, 1, 0.4)] },
    Recipe {
        input: "forestry:frozen_comb",
        time: 20,
        outputs: &[(WAX, 1, 0.8), (DROP, 1, 0.7), ("minecraft:snowball", 1, 0.4), ("forestry:crystalline_pollen_cluster", 1, 0.2)],
    },
    Recipe { input: "forestry:silky_comb", time: 20, outputs: &[(DROP, 1, 1.0), ("forestry:silky_propolis", 1, 0.8)] },
    Recipe { input: "forestry:parched_comb", time: 20, outputs: &[(WAX, 1, 1.0), (DROP, 1, 0.9)] },
    Recipe { input: "forestry:mysterious_comb", time: 20, outputs: &[("forestry:pulsating_propolis", 1, 1.0), (DROP, 1, 0.4)] },
    Recipe { input: "forestry:powdery_comb", time: 20, outputs: &[(DROP, 1, 0.2), (WAX, 1, 0.2), ("minecraft:gunpowder", 1, 0.9)] },
    Recipe { input: "forestry:wheaten_comb", time: 20, outputs: &[(DROP, 1, 0.2), (WAX, 1, 0.2), ("minecraft:wheat", 1, 0.8)] },
    Recipe { input: "forestry:mossy_comb", time: 20, outputs: &[(WAX, 1, 1.0), (DROP, 1, 0.9)] },
    Recipe {
        input: "forestry:mellow_comb",
        time: 20,
        outputs: &[("forestry:honeydew", 1, 0.6), (WAX, 1, 0.2), ("minecraft:quartz", 1, 0.3)],
    },
    Recipe {
        input: "forestry:silky_propolis",
        time: 5,
        outputs: &[("forestry:silk_wisp", 1, 0.6), ("forestry:propolis", 1, 0.1)],
    },
    // Not Forestry's: vanilla's honeycomb and honey bottle spin like a honey comb.
    Recipe { input: "minecraft:honeycomb", time: 20, outputs: &[(WAX, 1, 1.0), (DROP, 1, 0.9)] },
    Recipe { input: "minecraft:honey_bottle", time: 10, outputs: &[(DROP, 4, 1.0), ("minecraft:glass_bottle", 1, 1.0)] },
];

pub fn recipe(input: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.input == input)
}

/// What it keeps besides its slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub energy: u32,
    pub progress: u32,
}

/// One tick: work on the input with power (and any cranking), and when done, its products into
/// the output slots, all or none. `outputs` are the output slots' items and counts.
pub fn tick(
    s: &mut State,
    input: Option<&str>,
    outputs: &mut [Option<(String, u32)>],
    cranked: u32,
    rng: &mut Rng,
) -> bool {
    let Some(r) = input.and_then(recipe) else {
        s.progress = 0;
        return false;
    };
    let need = r.time * TICKS_PER_TIME;
    if s.progress < need {
        if s.energy >= USAGE {
            s.energy -= USAGE;
            s.progress += 1;
        }
        s.progress = (s.progress + cranked).min(need);
        if s.progress < need {
            return false;
        }
    }
    let mut trial = outputs.to_vec();
    for (item, count, chance) in r.outputs {
        if rng.float() >= *chance {
            continue;
        }
        let max = 64;
        let mut left = *count;
        for slot in trial.iter_mut() {
            if let Some((id, n)) = slot
                && id == item
                && *n < max
            {
                let add = left.min(max - *n);
                *n += add;
                left -= add;
            }
        }
        for slot in trial.iter_mut() {
            if left > 0 && slot.is_none() {
                *slot = Some(((*item).to_owned(), left));
                left = 0;
            }
        }
        if left > 0 {
            // No room: it waits, done, until there is.
            return false;
        }
    }
    outputs.clone_from_slice(&trial);
    s.progress = 0;
    true
}

static CRANKED: LazyLock<Mutex<HashMap<[i32; 3], u32>>> = LazyLock::new(Default::default);

pub fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer { facing: None,
        capacity: CAPACITY as i32,
        max_insert: CAPACITY as i32,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

pub fn container() -> ModContainer {
    let outs: Vec<usize> = (1..SLOTS).collect();
    let side: Vec<usize> = (0..SLOTS).collect();
    ModContainer { facing: None,
        slots: SLOTS,
        faces: [outs.clone(), vec![0], side.clone(), side.clone(), side.clone(), side],
        inputs: vec![0],
        outputs: outs,
        menu: Some(CENTRIFUGE.to_owned()),
    }
}

/// A right-click on the centrifuge: sneaking with an empty hand turns its crank, otherwise its
/// screen opens (sneaking with something in hand places it).
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if level.block(host, click.pos)?.id(host) != CENTRIFUGE {
        return None;
    }
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    if sneaking && click.stack.is_some() {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    if sneaking {
        if let Ok(mut c) = CRANKED.lock() {
            *c.entry(click.pos).or_default() += CRANK;
        }
        let at = click.pos.map(|v| f64::from(v) + 0.5);
        level.play_sound(host, "minecraft:block.grindstone.use", at, mod_api::SoundSource::Blocks, 0.5, 1.4);
        return Some(());
    }
    let entity = host.block_entity(level, click.pos)?;
    let _ = player.open_menu(host, entity);
    Some(())
}

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

fn state_of(nbt: &Compound) -> State {
    State {
        energy: int(nbt, "energy").unwrap_or(0).clamp(0, i64::from(CAPACITY)) as u32,
        progress: int(nbt, "progress").unwrap_or(0).clamp(0, 10_000) as u32,
    }
}

fn write_state(nbt: &mut Compound, s: &State) {
    nbt.insert(key(nbt, "energy"), Tag::Int(s.energy as i32));
    nbt.insert(key(nbt, "progress"), Tag::Int(s.progress as i32));
}

pub struct CentrifugePart;

#[mod_api::horizon_part]
impl BlockPart for CentrifugePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CentrifugePart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == CENTRIFUGE {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let host: &dyn Host = host;
        let stacks: Vec<Option<ItemStack>> = (0..SLOTS).map(|i| event.entity.items.get(i).cloned().flatten()).collect();
        let input = stacks[0].as_ref().map(|s| s.item().id(host));
        let outs: Vec<Option<(String, u32)>> = stacks[1..].iter().map(|s| s.as_ref().map(|s| (s.item().id(host), s.count()))).collect();
        let cranked = CRANKED.lock().ok().and_then(|mut c| c.remove(&event.pos)).unwrap_or(0);
        let before = state_of(&event.entity.nbt);
        let mut s = before;
        let mut now = outs.clone();
        let mut rng = Rng::new(crate::housing::seed(event.pos));
        let done = tick(&mut s, input.as_deref(), &mut now, cranked, &mut rng);
        let need = input.as_deref().and_then(recipe).map_or(0, |r| r.time * TICKS_PER_TIME);
        let data = vec![(s.energy & 0xFFFF) as i32, (s.energy >> 16) as i32, s.progress as i32, need as i32];
        if !done && s == before && event.entity.data == data {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let entity = &mut *event.entity;
        if entity.items.len() < SLOTS {
            entity.items.resize(SLOTS, None);
        }
        if done {
            for (i, slot) in now.iter().enumerate() {
                if *slot == outs[i] {
                    continue;
                }
                entity.items[i + 1] = slot.as_ref().and_then(|(id, n)| {
                    let mut st = match &stacks[i + 1] {
                        Some(old) if old.item().id(host) == *id => old.clone(),
                        _ => crate::stack_of(host, id)?,
                    };
                    st.set_count(*n).ok()?;
                    Some(st)
                });
            }
            entity.items[0] = stacks[0].clone().and_then(|st| st.shrink(1));
        }
        write_state(&mut entity.nbt, &s);
        entity.data = data;
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != CENTRIFUGE {
            return None;
        }
        let mut slots = vec![Some([30.0, 37.0])];
        for row in 0..3 {
            for col in 0..3 {
                slots.push(Some([98.0 + 18.0 * col as f32, 19.0 + 18.0 * row as f32]));
            }
        }
        Some(Screen { armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
            width: 176.0,
            height: 166.0,
            slots: slots.into_iter().map(|s| s.map(|position| mod_api::ScreenSlot { position, no_item_icon: None })).collect(),
            inventory_x: 8.0,
            inventory_y: 84.0,
            own_labels: false,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != CENTRIFUGE {
            return;
        }
        let [x, y] = event.origin;
        let get = |i: usize| event.data.get(i).copied().unwrap_or(0);
        let energy = (get(0) as u32 & 0xFFFF) | ((get(1) as u32 & 0xFFFF) << 16);
        let (progress, need) = (get(2).max(0) as f32, get(3).max(0) as f32);
        let draw = &mut *event.draw;
        draw.sprite("forestry:gui/centrifuge", [0.0, 0.0, 176.0, 166.0], [x, y, 176.0, 166.0], None);
        // The socket's spindle fills with the work done.
        if need > 0.0 && progress > 0.0 {
            let h = (16.0 * progress / need).round().min(16.0);
            draw.fill([x + 59.0, y + 37.0 + 16.0 - h, 2.0, h], 0xFFE0_B030);
        }
        // Its power, at the right.
        let (bx, by, bh) = (x + 160.0, y + 19.0, 52.0);
        draw.fill([bx - 1.0, by - 1.0, 6.0, bh + 2.0], 0xFF37_3737);
        draw.fill([bx, by, 4.0, bh], 0xFF10_1810);
        let h = (bh * energy.min(CAPACITY) as f32 / CAPACITY as f32).round();
        if h > 0.0 {
            draw.fill([bx, by + bh - h, 4.0, h], 0xFFB0_2020);
        }
        let text = format!("{energy} FE");
        let w = draw.text_width(&text);
        draw.text(&text, [x + 168.0 - w, y + 73.0], 0xFF40_4040, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comb_takes_100_powered_ticks() {
        let mut s = State { energy: CAPACITY, progress: 0 };
        let mut outs = vec![None; 9];
        let mut rng = Rng::new(4);
        let mut ticks = 0;
        while !tick(&mut s, Some("forestry:honey_comb"), &mut outs, 0, &mut rng) {
            ticks += 1;
            assert!(ticks < 1000);
        }
        // Done on the 100th tick.
        assert_eq!(ticks + 1, 100);
        assert_eq!(s.energy, 0);
        assert_eq!(outs[0], Some((WAX.to_owned(), 1)));
    }

    #[test]
    fn five_turns_of_the_crank_do_a_comb() {
        let mut s = State::default();
        let mut outs = vec![None; 9];
        let mut rng = Rng::new(4);
        let done: Vec<bool> = (0..5).map(|_| tick(&mut s, Some("forestry:mossy_comb"), &mut outs, CRANK, &mut rng)).collect();
        assert_eq!(done, [false, false, false, false, true]);
    }

    #[test]
    fn it_waits_for_room_and_ignores_what_it_cannot_spin() {
        let mut s = State { energy: CAPACITY, progress: 99 };
        let mut outs: Vec<Option<(String, u32)>> = (0..9).map(|_| Some(("minecraft:stone".to_owned(), 64))).collect();
        let mut rng = Rng::new(4);
        assert!(!tick(&mut s, Some("forestry:honey_comb"), &mut outs, 0, &mut rng));
        assert_eq!(s.progress, 100);
        assert!(!tick(&mut s, Some("minecraft:dirt"), &mut outs, 0, &mut rng));
        assert_eq!(s.progress, 0);
    }

    #[test]
    fn every_comb_but_the_irradiated_spins() {
        for comb in ["honey", "cocoa", "simmering", "stringy", "frozen", "dripping", "silky", "parched", "mysterious", "powdery", "wheaten", "mossy", "mellow"] {
            assert!(recipe(&format!("forestry:{comb}_comb")).is_some(), "{comb}");
        }
    }
}
