//! Fairy Jars in the game: the jar's fairies on its item, catching fairies, setting a jar down as
//! a block whose fairies float in it (as Supplementaries' jar shows what it holds), and taking it
//! up again.
//!
//! A Jar of Fairy keeps its fairies in `minecraft:custom_data` (`fairy`, the mob kind, and
//! `count`) and names its kind in `minecraft:custom_model_data` for its item model. A jar set down
//! is the block `kappa_tech:fairy_jar_block`, whose block entity keeps the same two.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound,
    EntityInteractEvent, Hand, Host, InteractionResult, ItemStack, LevelRef, ModelPart, PlayerRef, ServerHost,
    SoundSource, Tag,
};

use crate::fairies::{self, Catch, Fairy, JAR_MAX};
use crate::machines::{FAIRY_JAR, JAR_OF_FAIRY};

pub const JAR_BLOCK: &str = "kappa_tech:fairy_jar_block";
const FAIRY: &str = "fairy";
const COUNT: &str = "count";

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

/// The fairies a compound names (`fairy` and `count`).
pub fn fairies_in(nbt: &Compound) -> Option<(&'static Fairy, u32)> {
    let Some(Tag::String(kind)) = nbt.get(&key(nbt, FAIRY)) else { return None };
    let fairy = fairies::fairy(&kind.to_string_lossy())?;
    let count = match nbt.get(&key(nbt, COUNT)) {
        Some(Tag::Int(n)) => (*n).clamp(1, JAR_MAX as i32) as u32,
        _ => 1,
    };
    Some((fairy, count))
}

fn data_of(fairy: &Fairy, count: u32) -> Compound {
    let mut c = Compound::new();
    c.insert(FAIRY.into(), Tag::String(fairy.kind.into()));
    c.insert(COUNT.into(), Tag::Int(count.clamp(1, JAR_MAX) as i32));
    c
}

/// The fairies of a Jar of Fairy stack: a bare one, from before jars held kinds, holds one fairy.
pub fn jar_fairies(host: &dyn Host, stack: &ItemStack) -> Option<(&'static Fairy, u32)> {
    if stack.item().id(host) != JAR_OF_FAIRY {
        return None;
    }
    let held = stack.components().and_then(|c| match { let n = c.as_nbt(); n.get(&key(&n, "minecraft:custom_data")).cloned() } {
        Some(Tag::Compound(data)) => fairies_in(&data),
        _ => None,
    });
    Some(held.unwrap_or((&fairies::FAIRIES[0], 1)))
}

/// A Jar of Fairy holding `count` fairies of `fairy`.
pub fn jar_stack(host: &dyn Host, fairy: &Fairy, count: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(JAR_OF_FAIRY).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data_of(fairy, count)));
    let mut model = Compound::new();
    model.insert("strings".into(), Tag::List(vec![Tag::String(fairy.short().into())]));
    patch.insert("minecraft:custom_model_data".into(), Tag::Compound(model));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// A set-down jar milked by the boiler under it: now and then one fairy fewer, and with none left
/// the jar is an empty one.
pub fn milked(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], fairy: &'static Fairy, count: u32) {
    match fairies::after_milking(count, fairies::roll()) {
        n if n == count => {}
        0 => {
            let Some(air) = host.block_state_id("minecraft:air") else { return };
            if level.set_block(host, pos, air, mod_api::BlockUpdateFlags::default()).is_ok()
                && let Some(jar) = crate::stack_of(host, FAIRY_JAR)
            {
                crate::drop_stack(host, level, pos, jar);
            }
        }
        n => {
            if let Some(entity) = host.block_entity(level, pos) {
                let _ = entity.replace_data(host, data_of(fairy, n));
            }
        }
    }
}

/// The stack a jar code stands for (see [`fairies::jar_code`]).
pub fn stack_of_code(host: &dyn Host, code: &str) -> Option<ItemStack> {
    let (fairy, count) = fairies::parse_jar(code)?;
    jar_stack(host, fairy, count)
}

fn action_bar(host: &mut dyn ServerHost, player: PlayerRef, line: impl Into<String>) {
    let _ = player.action_bar(host, mod_api::Text::literal(line.into()));
}

/// The inventory slot of `hand`: the selected hotbar slot, or 40 for the off hand.
fn hand_slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    if hand == Hand::Off { Some(40) } else { player.selected_slot(host).map(|s| s as u32) }
}

fn creative(host: &dyn Host, player: PlayerRef) -> bool {
    player.has_infinite_materials(host) == Some(true)
}

/// A Fairy Jar or a Jar of Fairy used on a mob. Only Touhou Mobs' fairies are caught, a jar's
/// fairies are all of one kind, and a jar holds eight at most; on any other mob the jar does
/// nothing, and says so.
pub fn catch(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let item = stack.item().id(host);
    if item != FAIRY_JAR && item != JAR_OF_FAIRY {
        return None;
    }
    let player = host.players().acting_player()?;
    if !crate::fresh_click(player.uuid()) {
        return Some(InteractionResult::Consume);
    }
    let Some(caught) = fairies::fairy(event.kind) else {
        action_bar(host, player, "Only the fairies of Touhou Mobs fit in a Fairy Jar");
        return Some(InteractionResult::Consume);
    };
    let held = jar_fairies(host, stack);
    let count = match fairies::catch(held, caught) {
        Catch::Caught(n) => n,
        Catch::OtherKind => {
            let (f, _) = held?;
            action_bar(host, player, format!("This jar holds only {}", f.plural));
            return Some(InteractionResult::Consume);
        }
        Catch::Full => {
            action_bar(host, player, format!("This jar is full: {}", caught.count_name(JAR_MAX)));
            return Some(InteractionResult::Consume);
        }
    };
    let fairy_entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let slot = hand_slot(host, player, event.hand)?;
    let jar = jar_stack(host, caught, count)?;
    let rest = if held.is_none() && !creative(host, player) { stack.clone().shrink(1) } else { None };
    if !fairy_entity.discard(host) {
        return Some(InteractionResult::Consume);
    }
    if held.is_some() || rest.is_none() {
        // A jar of fairies (or the last empty jar) becomes the fuller jar where it is.
        let _ = player.set_inventory_slot(host, slot, Some(jar));
    } else {
        let _ = player.set_inventory_slot(host, slot, rest);
        if player.give_stack(host, jar.clone()).is_err() {
            drop_at_player(host, player, jar);
        }
    }
    if let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) {
        level.play_sound(host, "minecraft:item.bottle.fill", at, SoundSource::Players, 1.0, 1.4);
    }
    action_bar(host, player, format!("Caught! The jar holds {}", caught.count_name(count)));
    Some(InteractionResult::SuccessServer)
}

fn drop_at_player(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) else { return };
    let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 0);
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], s: &str, pitch: f32) {
    level.play_sound(host, s, pos.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, 1.0, pitch);
}

/// The fairies of the jar block at `pos`, if one stands there.
fn placed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(mod_api::BlockEntityRef, &'static Fairy, u32)> {
    if level.block(host, pos)?.id(host) != JAR_BLOCK {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let (fairy, count) = fairies_in(&entity.data(host)?)?;
    Some((entity, fairy, count))
}

/// A right-click on a block: a Jar of Fairy is set down on the face clicked; a jar standing there
/// takes in the held jar's fairies of its kind, shows what it holds to an empty hand, and is taken
/// up by a sneaking empty hand. `None` when it is none of these, so the click goes on as usual.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let here = level.block(host, click.pos)?.id(host);
    let held = click.stack.and_then(|s| jar_fairies(host, s).map(|f| (s, f)));
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    if here == JAR_BLOCK {
        let (entity, fairy, count) = placed(host, level, click.pos)?;
        if !crate::fresh_click(click.player) {
            return Some(());
        }
        match held {
            Some((_, (f, n))) if f.kind == fairy.kind => {
                let room = JAR_MAX - count;
                let moved = room.min(n);
                if moved == 0 {
                    action_bar(host, player, format!("This jar is full: {}", fairy.count_name(JAR_MAX)));
                    return Some(());
                }
                entity.replace_data(host, data_of(fairy, count + moved)).ok()?;
                let slot = hand_slot(host, player, click.hand)?;
                let left = if n > moved { jar_stack(host, f, n - moved) } else { ItemStack::new(host.item_key(&mod_api::Identifier::parse(FAIRY_JAR).ok()?)?, 1) };
                if !creative(host, player) {
                    let _ = player.set_inventory_slot(host, slot, left);
                }
                sound(host, level, click.pos, "minecraft:item.bottle.empty", 1.4);
                action_bar(host, player, format!("The jar holds {}", fairy.count_name(count + moved)));
            }
            Some((_, _)) => action_bar(host, player, format!("This jar holds only {}", fairy.plural)),
            None if click.stack.is_some() => return None,
            None if sneaking => {
                let jar = jar_stack(host, fairy, count)?;
                let air = host.block_state_id("minecraft:air")?;
                level.set_block(host, click.pos, air, mod_api::BlockUpdateFlags::default()).ok()?;
                let slot = hand_slot(host, player, click.hand)?;
                let _ = player.set_inventory_slot(host, slot, Some(jar));
                sound(host, level, click.pos, "minecraft:block.glass.break", 1.6);
            }
            None => {
                let (milk, secs) = fairies::milking(fairy, count);
                action_bar(
                    host,
                    player,
                    format!(
                        "A jar of {} ({}): {milk} Fairy Milk every {secs}s in a Kappa Extractor. Sneak to take it up",
                        fairy.count_name(count),
                        fairy.rarity.name()
                    ),
                );
            }
        }
        return Some(());
    }
    // Setting a held jar down.
    let (stack, (fairy, count)) = held?;
    if crate::machines::Kind::of_block(&here).is_some() {
        return None;
    }
    let face = click.hit.face;
    let target = [click.pos[0] + face[0], click.pos[1] + face[1], click.pos[2] + face[2]];
    let at_target = level.block(host, target)?.id(host);
    if !is_air(&at_target) {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let state = host.block_state_id(JAR_BLOCK)?;
    player.place_block(host, level, target, state, true).ok()?;
    let entity = host.block_entity(level, target)?;
    if entity.replace_data(host, data_of(fairy, count)).is_err() {
        // A jar block that couldn't keep the fairies goes again, and the jar stays in hand.
        let air = host.block_state_id("minecraft:air")?;
        let _ = level.set_block(host, target, air, mod_api::BlockUpdateFlags::default());
        return Some(());
    }
    if !creative(host, player) {
        let slot = hand_slot(host, player, click.hand)?;
        let _ = player.set_inventory_slot(host, slot, stack.clone().shrink(1));
    }
    sound(host, level, target, "minecraft:block.glass.place", 1.3);
    Some(())
}

/// A jar block broken: its jar drops with its fairies (its loot table drops nothing), except for a
/// creative player.
pub fn broken(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(player) = host.players().acting_player() else { return };
    if creative(host, player) {
        return;
    }
    let Some(level) = player.level(host) else { return };
    let Some((_, fairy, count)) = placed(host, level, pos) else { return };
    let Some(jar) = jar_stack(host, fairy, count) else { return };
    let [x, y, z] = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.spawn_item(host, x, y, z, jar, 10);
}

// ---- Drawing a jar's fairies ----

/// The fairies' models as Touhou Mobs registers them, baked once each.
static BAKED: LazyLock<Mutex<HashMap<&'static str, ModelPart>>> = LazyLock::new(Default::default);

/// Where the fairies of a jar of `count` float, in blocks from the jar's middle, and how big.
pub fn spots(count: u32) -> (&'static [[f32; 2]], f32) {
    match count {
        1 => (&[[0.0, 0.0]], 0.24),
        2 => (&[[-0.12, 0.0], [0.12, 0.0]], 0.19),
        _ => (&[[0.0, -0.12], [-0.11, 0.07], [0.11, 0.07]], 0.17),
    }
}

pub struct JarPart;

#[mod_api::horizon_part]
impl BlockPart for JarPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for JarPart {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    /// The jar's fairies, up to three of them, float and turn inside the glass, each its own
    /// model as Touhou Mobs draws it.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((fairy, count)) = fairies_in(&event.entity.nbt) else { return };
        let Ok(mut baked) = BAKED.lock() else { return };
        if !baked.contains_key(fairy.layer) {
            // Touhou Mobs not on: the jar shows empty.
            let Some(part) = host.bake_layer(fairy.layer) else { return };
            baked.insert(fairy.layer, part);
        }
        let Some(root) = baked.get_mut(fairy.layer) else { return };
        root.reset_all_poses();
        let draw = &mut *event.draw;
        let time = draw.game_time() as f32 + draw.partial();
        let seed = (event.pos[0] * 31 + event.pos[2] * 17 + event.pos[1]) as f32;
        let (spots, size) = spots(count);
        for (i, [dx, dz]) in spots.iter().enumerate() {
            let phase = seed + i as f32 * 2.1;
            let bob = (time * 0.08 + phase).sin() * 0.04;
            let turn = (time * 1.5 + phase * 40.0) % 360.0;
            // Wings flutter.
            let flap = (time * 0.9 + phase).sin() * 0.35;
            for (name, sign) in [("rightWing", -1.0), ("rightWing2", -1.0), ("leftWing", 1.0), ("leftWing2", 1.0)] {
                if let Some(p) = root.get_child_mut(name) {
                    p.reset_pose();
                    p.y_rot += flap * sign;
                }
            }
            draw.push();
            // The fairy's feet a little above the jar's floor, its middle on the spot.
            draw.translate([0.5 + dx, 0.08 + bob + 0.05, 0.5 + dz]);
            draw.rotate_about([0.0, 1.0, 0.0], turn, [0.0, 0.0, 0.0]);
            draw.scale([size, -size, -size]);
            draw.translate([0.0, -1.501, 0.0]);
            draw.model_part(root, fairy.sprite, 0xFFFF_FFFF);
            draw.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jar_keeps_its_fairies_in_its_data() {
        let f = fairies::fairy("thmobs:moon_fairy").unwrap();
        let (g, n) = fairies_in(&data_of(f, 4)).unwrap();
        assert_eq!((g.kind, n), (f.kind, 4));
        assert_eq!(fairies_in(&data_of(f, 40)).map(|(_, n)| n), Some(JAR_MAX));
        assert!(fairies_in(&Compound::new()).is_none());
    }

    #[test]
    fn the_fairies_fit_in_the_glass() {
        for count in 1..=JAR_MAX {
            let (spots, size) = spots(count);
            assert!(!spots.is_empty() && spots.len() <= 3);
            for [dx, dz] in spots {
                // The glass runs from 3/16 to 13/16; a fairy is about a block and a half tall and a
                // block wide with its wings.
                assert!((0.5 + dx - size * 0.5) > 3.0 / 16.0 - 0.06 && (0.5 + dx + size * 0.5) < 13.0 / 16.0 + 0.06);
                assert!((0.5 + dz - size * 0.5) > 3.0 / 16.0 - 0.06 && (0.5 + dz + size * 0.5) < 13.0 / 16.0 + 0.06);
                assert!(0.13 + 0.04 + size * 1.5 < 12.0 / 16.0 + 0.05, "{count}");
            }
        }
    }
}
