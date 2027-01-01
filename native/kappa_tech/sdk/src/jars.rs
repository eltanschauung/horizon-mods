//! Fairy Jars in the game: the jar's fairies on its item, catching fairies, setting a jar down as
//! a block whose fairies float in it (as Supplementaries' jar shows what it holds), and taking it
//! up again.
//!
//! A Jar of Fairy keeps its fairies in `minecraft:custom_data` (`fairy`, the mob kind, and
//! `count`) and names its kind in `minecraft:custom_model_data` for its item model. A jar set down
//! is the block `kappa_tech:fairy_jar_block`, whose block entity keeps the same.
//!
//! Fairies in a jar can be pacified, each with an Alice Dolls Pacifier (`pacified`, how many are),
//! and let out again. Touhou Mobs tells a pacified one by her tag: a flower can make her a friend.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound,
    EntityInteractEvent, Hand, Host, HostSide, InteractionResult, ItemPart, ItemStack, LevelRef, ModelPart, PlayerRef,
    ServerHost, SoundSource, Tag, UseItemEvent,
};

use crate::fairies::{self, Catch, Fairy, JAR_MAX};
use crate::machines::{FAIRY_JAR, JAR_OF_FAIRY};

pub const JAR_BLOCK: &str = "kappa_tech:fairy_jar_block";
const FAIRY: &str = "fairy";
const COUNT: &str = "count";
const CALM: &str = "pacified";
pub const PACIFIER: &str = "alice_dolls:pacifier";
/// Touhou Mobs' tags on a fairy who is calm, and on one who is a player's friend.
const TAME_TAG: &str = "thmobs.tame";
const FRIEND_TAG: &str = "thmobs.friend.";
/// Where she can be caught and befriended: not in Gensokyo.
const PLACES: [&str; 2] = ["minecraft:overworld", "minecraft:the_nether"];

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

/// How many of them are pacified.
fn calm_in(nbt: &Compound) -> u32 {
    let count = fairies_in(nbt).map_or(0, |(_, n)| n);
    match nbt.get(&key(nbt, CALM)) {
        Some(Tag::Int(n)) => (*n).clamp(0, count as i32) as u32,
        _ => 0,
    }
}

/// How many of a Jar of Fairy's are.
pub fn calm(stack: &ItemStack) -> u32 {
    match stack.components().and_then(|c| { let n = c.as_nbt(); n.get(&key(&n, "minecraft:custom_data")).cloned() }) {
        Some(Tag::Compound(data)) => calm_in(&data),
        _ => 0,
    }
}

/// A Jar of Fairy's jar code.
pub fn code_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    let (fairy, count) = jar_fairies(host, stack)?;
    Some(fairies::with_calm(fairies::jar_code(fairy, count), calm(stack)))
}

fn data_of(fairy: &Fairy, count: u32, calm: u32) -> Compound {
    let mut c = Compound::new();
    c.insert(FAIRY.into(), Tag::String(fairy.kind.into()));
    let count = count.clamp(1, JAR_MAX);
    c.insert(COUNT.into(), Tag::Int(count as i32));
    if calm > 0 {
        c.insert(CALM.into(), Tag::Int(calm.min(count) as i32));
    }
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

/// A Jar of Fairy holding `count` fairies of `fairy`, `calm` of them pacified.
pub fn jar_stack(host: &dyn Host, fairy: &Fairy, count: u32, calm: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(JAR_OF_FAIRY).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data_of(fairy, count, calm)));
    let mut model = Compound::new();
    model.insert("strings".into(), Tag::List(vec![Tag::String(fairy.shown.into())]));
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
                let calm = entity.data(host).map_or(0, |d| calm_in(&d));
                let _ = entity.replace_data(host, data_of(fairy, n, calm));
            }
        }
    }
}

/// The stack a jar code stands for (see [`fairies::jar_code`]).
pub fn stack_of_code(host: &dyn Host, code: &str) -> Option<ItemStack> {
    let (fairy, count) = fairies::parse_jar(code)?;
    jar_stack(host, fairy, count, fairies::calm_of(code))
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

/// A Fairy Jar or a Jar of Fairy used on a mob. Only fairies are caught, and only in the Overworld and the Nether; a
/// jar's fairies are all of one kind, and a jar holds eight at most; on any other mob the jar does
/// nothing, and says so. A friend isn't caught: the jar would forget whose she is.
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
        action_bar(host, player, "Only fairies fit in a Fairy Jar");
        return Some(InteractionResult::Consume);
    };
    if !PLACES.contains(&event.dimension) {
        action_bar(host, player, "Fairies can only be caught in the Overworld and the Nether");
        return Some(InteractionResult::Consume);
    }
    let fairy_entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let tags = fairy_entity.tags(host).unwrap_or_default();
    if tags.iter().any(|t| t.starts_with(FRIEND_TAG)) {
        action_bar(host, player, "She is a friend: no jar for her");
        return Some(InteractionResult::Consume);
    }
    let calm = calm(stack) + u32::from(tags.iter().any(|t| t == TAME_TAG));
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
    let slot = hand_slot(host, player, event.hand)?;
    let jar = jar_stack(host, caught, count, calm)?;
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

/// A Pacifier for the next fairy in `player`'s jar in `hand`, out of what they carry.
fn pacify(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> Option<String> {
    let slot = hand_slot(host, player, hand)?;
    let carried = player.inventory_slots(host)?;
    let stack = carried.iter().find(|(i, _)| *i == slot)?.1.clone();
    let (fairy, count) = jar_fairies(host, &stack)?;
    let calm = calm(&stack);
    if calm >= count {
        return Some("All pacified: sneak and right-click a block to let one out".into());
    }
    let jar = jar_stack(host, fairy, count, calm + 1)?;
    let pays = !creative(host, player) && !player.entity().tags(host).unwrap_or_default().iter().any(|t| t == "lunatic.no_cost");
    if pays {
        let Some((at, pacifier)) = carried.into_iter().find(|(_, s)| s.item().id(host) == PACIFIER) else {
            return Some("Each fairy in the jar needs a Pacifier".into());
        };
        let _ = player.set_inventory_slot(host, at, pacifier.shrink(1));
    }
    let _ = player.set_inventory_slot(host, slot, Some(jar));
    if let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) {
        level.play_sound(host, "minecraft:entity.allay.item_taken", at, SoundSource::Players, 1.0, 1.2);
    }
    Some(format!("Pacified {} of {count}", calm + 1))
}

/// On the Jar of Fairy, used in the air.
pub struct Pacify;

impl ItemPart for Pacify {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::UseItem)]
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        // The click that caught one, or let one out, is not for this.
        if crate::fresh_click(event.player)
            && let Some(line) = pacify(host, player, event.hand)
        {
            action_bar(host, player, line);
        }
        Some(InteractionResult::Success)
    }
}

/// Lets one fairy out of `player`'s jar in `hand` at `at`, a pacified one first.
fn let_out(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, hand: Hand, stack: &ItemStack, at: [i32; 3]) -> Option<()> {
    let (fairy, count) = jar_fairies(host, stack)?;
    let calm = calm(stack);
    let slot = hand_slot(host, player, hand)?;
    let left = if count > 1 { jar_stack(host, fairy, count - 1, calm.saturating_sub(1))? } else { crate::stack_of(host, FAIRY_JAR)? };
    let mut nbt = Compound::new();
    if calm > 0 {
        nbt.insert("Tags".into(), Tag::List(vec![Tag::String(TAME_TAG.into())]));
        nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    }
    let spot = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.1, f64::from(at[2]) + 0.5];
    let Some(id) = host.summon(level.dimension_id(), fairy.kind, spot, nbt) else {
        action_bar(host, player, "She won't come out here");
        return Some(());
    };
    if let Some(living) = host.entity(id).and_then(|e| host.living(e))
        && let Some(most) = living.max_health(host)
    {
        living.set_health(host, most);
    }
    let _ = player.set_inventory_slot(host, slot, Some(left));
    sound(host, level, at, "minecraft:item.bottle.empty", 1.4);
    let line = if calm > 0 { "She is out, and calm: offer her a flower" } else { "She is out, and as wild as before" };
    action_bar(host, player, line);
    Some(())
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
        let calm_here = entity.data(host).map_or(0, |d| calm_in(&d));
        if !crate::fresh_click(click.player) {
            return Some(());
        }
        match held {
            Some((stack, (f, n))) if f.kind == fairy.kind => {
                let room = JAR_MAX - count;
                let moved = room.min(n);
                if moved == 0 {
                    action_bar(host, player, format!("This jar is full: {}", fairy.count_name(JAR_MAX)));
                    return Some(());
                }
                // The pacified go first.
                let calm = calm(stack);
                let calm_moved = calm.min(moved);
                entity.replace_data(host, data_of(fairy, count + moved, calm_here + calm_moved)).ok()?;
                let slot = hand_slot(host, player, click.hand)?;
                let left = if n > moved { jar_stack(host, f, n - moved, calm - calm_moved) } else { ItemStack::new(host.item_key(&mod_api::Identifier::parse(FAIRY_JAR).ok()?)?, 1) };
                if !creative(host, player) {
                    let _ = player.set_inventory_slot(host, slot, left);
                }
                sound(host, level, click.pos, "minecraft:item.bottle.empty", 1.4);
                action_bar(host, player, format!("The jar holds {}", fairy.count_name(count + moved)));
            }
            Some((_, _)) => action_bar(host, player, format!("This jar holds only {}", fairy.plural)),
            None if click.stack.is_some() => return None,
            None if sneaking => {
                let jar = jar_stack(host, fairy, count, calm_here)?;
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
    if sneaking {
        return let_out(host, player, level, click.hand, stack, target);
    }
    let state = host.block_state_id(JAR_BLOCK)?;
    player.place_block(host, level, target, state, true).ok()?;
    let entity = host.block_entity(level, target)?;
    if entity.replace_data(host, data_of(fairy, count, calm(stack))).is_err() {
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
    let Some((entity, fairy, count)) = placed(host, level, pos) else { return };
    let calm = entity.data(host).map_or(0, |d| calm_in(&d));
    let Some(jar) = jar_stack(host, fairy, count, calm) else { return };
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
        let (g, n) = fairies_in(&data_of(f, 4, 0)).unwrap();
        assert_eq!((g.kind, n), (f.kind, 4));
        assert_eq!(fairies_in(&data_of(f, 40, 0)).map(|(_, n)| n), Some(JAR_MAX));
        assert_eq!((calm_in(&data_of(f, 4, 0)), calm_in(&data_of(f, 4, 3)), calm_in(&data_of(f, 4, 9))), (0, 3, 4));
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
