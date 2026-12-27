//! The soulbound heart: every player has one, in Curios' Heart slot, and never loses it.
//!
//! It is named for who the player is: a Kappa Heart for Nitori, an Artificial Heart for a doll, an
//! Oni Heart for an oni, by the race tags of the character they play (Horizon's characters, which
//! Lunatic brings; `mixins/race.rs` tells them here). It holds their Virtual Experience (the blue
//! levels) and up to 5 Point Energy. A kappa's holds 1 less, but 5,000,000 FE too: their tools
//! take what they lack from it, and spend a tenth less.
//!
//! What it holds is kept with the player (`energies.rs`), not in the item, so the item is only
//! ever a picture of it: one is put back each second where it is missing, any elsewhere is taken
//! away, and Curios (0.1.3 on) lets nothing out of the slot that is tagged `curios:bound`.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockClick, Compound, ENERGY, EntityRef, Holder, HostTransaction,
    ITEM_STACKS, ItemEntityRef, ItemResource, ItemStack, PlayerRef, ServerHost, StackList, Tag,
};

use crate::energies;

pub const HEART: &str = "kappa_tech:heart";
/// The Point Energy a heart holds, and a kappa's.
pub const POINTS: u64 = 5;
pub const KAPPA_POINTS: u64 = 4;
/// The FE a kappa's heart holds, and the most one click on a cell takes into it.
pub const KAPPA_FE: u64 = 5_000_000;
const SIP: u32 = 500_000;

/// The heart's PE and its most, each second, as Gensokyo Flight keeps it: the heart item shows it.
static SHOWN: AttachmentType<(i32, i32)> = AttachmentType {
    namespace: "gensokyo_flight_native",
    name: "heart_shown",
    default: || (0, 0),
    codec: Some(AttachmentCodec { encode: encode_shown, decode: decode_shown }),
    copy_on_death: true,
    sync: false,
};

fn encode_shown(s: &(i32, i32)) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Int(s.0)), ("max".into(), Tag::Int(s.1))].into())
}

fn decode_shown(data: &Compound) -> Result<(i32, i32), AttachmentError> {
    match (data.get(&"pe".into()), data.get(&"max".into())) {
        (Some(Tag::Int(pe)), Some(Tag::Int(max))) => Ok((*pe, *max)),
        _ => Err(AttachmentError::Decode),
    }
}

/// The PE and most of `player`'s Gensokyo Flight heart, once it has said.
fn flight_heart(host: &mut dyn ServerHost, player: u128) -> Option<(i32, i32)> {
    SHOWN.get_existing(host, Holder::Player(player)).ok().flatten().filter(|s| s.1 > 0)
}

/// The hearts, by race tag: the first a character has is theirs, so the particular come before
/// the general (Marisa is a magician before a human, Kasen an oni before a hermit).
const HEARTS: [(&str, &str, &str); 46] = [
    ("doll", "Artificial Heart", "#C8A078"),
    ("kappa", "Kappa Heart", "#55FFFF"),
    ("oni", "Oni Heart", "#FFAA00"),
    ("vampire", "Vampire Heart", "#AA0000"),
    ("devil", "Devil Heart", "#AA0000"),
    ("magician", "Magician Heart", "#AA00AA"),
    ("ice_fairy", "Ice Fairy Heart", "#55FFFF"),
    ("lampad_fairy", "Hell Fairy Heart", "#FF5555"),
    ("flower_fairy", "Flower Fairy Heart", "#FF55FF"),
    ("fairy", "Fairy Heart", "#55FF55"),
    ("satori", "Satori Heart", "#FF55FF"),
    ("crow_tengu", "Crow Tengu Heart", "#555555"),
    ("wolf_tengu", "Wolf Tengu Heart", "#AAAAAA"),
    ("tengu", "Tengu Heart", "#AAAAAA"),
    ("lunarian", "Lunarian Heart", "#FFFF55"),
    ("hourai_immortal", "Immortal Heart", "#FF5555"),
    ("former_moon_rabbit", "Moon Rabbit Heart", "#FF55FF"),
    ("earth_rabbit", "Rabbit Heart", "#AA55FF"),
    ("half_phantom", "Half Phantom Heart", "#FFFFFF"),
    ("ship_phantom", "Drowned Heart", "#55FFFF"),
    ("ghost", "Ghost Heart", "#FFFFFF"),
    ("jiangshi", "Jiangshi Heart", "#5555FF"),
    ("hermit", "Hermit Heart", "#55FFFF"),
    ("celestial", "Celestial Heart", "#FFFF55"),
    ("divine_spirit", "Divine Spirit Heart", "#FFFF55"),
    ("living_god", "Living God Heart", "#55FF55"),
    ("poverty_god", "Poverty God Heart", "#5555FF"),
    ("pestilence_god", "Pestilence God Heart", "#FFAA00"),
    ("god", "God Heart", "#FFAA00"),
    ("nekomata", "Nekomata Heart", "#FFAA00"),
    ("kitsune", "Kitsune Heart", "#FFAA00"),
    ("tube_fox", "Tube Fox Heart", "#FFAA00"),
    ("shikigami", "Shikigami Heart", "#FFAA00"),
    ("yuki_onna", "Frozen Heart", "#55FFFF"),
    ("nightbug", "Insect Heart", "#00AA00"),
    ("karakase_obake", "Umbrella Heart", "#AA55FF"),
    ("amanojaku", "Contrary Heart", "#FF5555"),
    ("nue", "Nue Heart", "#555555"),
    ("oarfish", "Oarfish Heart", "#FF5555"),
    ("gap_youkai", "Gap Heart", "#AA00AA"),
    ("flower_youkai", "Flower Heart", "#55FF55"),
    ("darkness_youkai", "Dark Heart", "#555555"),
    ("miko", "Miko Heart", "#FF5555"),
    ("youkai", "Youkai Heart", "#AA55FF"),
    ("former_human", "Former Human Heart", "#AAAAAA"),
    ("human", "Human Heart", "#FF5555"),
];

/// The heart of someone with the race tags `race` (comma-separated), and its colour.
pub fn heart_of(race: &str) -> (&'static str, &'static str) {
    let has = |tag: &str| race.split(',').any(|t| t.trim().eq_ignore_ascii_case(tag));
    HEARTS.iter().find(|(tag, ..)| has(tag)).map_or(("Human Heart", "#FF5555"), |(_, name, color)| (name, color))
}

/// The players' race tags, as the game last told them.
static RACES: LazyLock<Mutex<HashMap<u128, String>>> = LazyLock::new(Default::default);

/// The game's: `player` plays a character with the tags `race` (none without a character).
pub fn note_race(player: u128, race: &str) {
    if let Ok(mut races) = RACES.lock()
        && races.get(&player).is_none_or(|r| r != race)
    {
        races.insert(player, race.to_owned());
    }
}

fn race_of(player: u128) -> Option<String> {
    RACES.lock().ok()?.get(&player).cloned()
}

pub fn is_kappa(player: u128) -> bool {
    race_of(player).is_some_and(|r| r.split(',').any(|t| t.trim().eq_ignore_ascii_case("kappa")))
}

/// The Point Energy `player`'s heart holds.
pub fn points_cap(player: u128) -> u64 {
    if is_kappa(player) { KAPPA_POINTS } else { POINTS }
}

/// What a tool's `cost` in FE is to `player`: a tenth less to a kappa, and a twentieth less with a
/// Nitori Doll on their back, rounded up.
pub fn tool_cost(player: u128, cost: u32) -> u32 {
    let cost = if is_kappa(player) { (cost * 9).div_ceil(10) } else { cost };
    if wears_nitori(player) { (cost * 19).div_ceil(20) } else { cost }
}

/// Alice Dolls' Nitori Doll, and the back slots Curios has.
const NITORI: &str = "alice_dolls:nitori_doll";
const BACK: [usize; 2] = [3, 10];

/// Who wears a Nitori Doll on their back, as of the last second.
static NITORI_WEARERS: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);

pub fn wears_nitori(player: u128) -> bool {
    NITORI_WEARERS.lock().is_ok_and(|w| w.contains(&player))
}

fn note_backs(host: &mut dyn ServerHost) {
    let mut wearers = HashSet::new();
    for player in host.players().server_players() {
        let holder = Holder::Player(player.uuid());
        let Ok(Some(items)) = ACCESSORIES.get_existing(host, holder) else { continue };
        let on_back = BACK.iter().filter_map(|&i| items.get(i).cloned().flatten()).any(|(item, _)| item.item().id(host) == NITORI);
        if on_back {
            wearers.insert(player.uuid());
        }
    }
    if let Ok(mut w) = NITORI_WEARERS.lock() {
        *w = wearers;
    }
}

/// Gensokyo Flight's tags: an FE heart, and flying under the heart now.
const FE_SPECIAL_TAG: &str = "gensokyo_flight.special.fe";
const HEART_ON_TAG: &str = "gensokyo_flight.heart_on";
/// What an FE heart takes off Kappa Tech's FE costs, and half again more in heart flight.
pub const FE_SHARE: f32 = 0.25;
pub const FE_FLYING: f32 = 1.5;

/// The share off `player`'s FE costs from their heart's special.
pub fn fe_share(host: &dyn ServerHost, player: u128) -> f32 {
    let Some(p) = host.players().server_players().into_iter().find(|p| p.uuid() == player) else { return 0.0 };
    fe_share_of(&p.entity().tags(host).unwrap_or_default())
}

fn fe_share_of(tags: &[String]) -> f32 {
    if !tags.iter().any(|t| t == FE_SPECIAL_TAG) {
        0.0
    } else if tags.iter().any(|t| t == HEART_ON_TAG) {
        FE_SHARE * FE_FLYING
    } else {
        FE_SHARE
    }
}

/// `cost` FE with `player`'s heart special taken off.
pub fn fe_cost(host: &dyn ServerHost, player: u128, cost: u32) -> u32 {
    let share = fe_share(host, player);
    if share <= 0.0 { cost } else { (cost as f32 * (1.0 - share)).ceil() as u32 }
}

/// Whether a kappa's heart has `cost` FE for a tool.
pub fn can_pay(host: &dyn ServerHost, player: u128, cost: u32) -> bool {
    is_kappa(player) && energies::of(host, player).heart_fe >= u64::from(fe_cost(host, player, cost))
}

/// Pays `cost` FE of a tool's work from a kappa's heart.
pub fn pay(host: &dyn ServerHost, player: u128, cost: u32) -> bool {
    is_kappa(player) && energies::take_heart_fe(host, player, u64::from(fe_cost(host, player, cost)))
}

// ---- The slot: Curios Horizon's own attachments, read and written as Lunatic does ----

const SLOT: usize = 9;
const SLOTS: usize = 11;

static ACCESSORIES: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "curios_horizon",
    name: "accessories",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: true,
    sync: true,
};

/// The slots Curios has on. From before it had a Heart slot (0.1.1) there is no `enabled_more`,
/// and nothing is put where that version would not know it.
static ENABLED: AttachmentType<u16> = AttachmentType {
    namespace: "curios_horizon",
    name: "enabled",
    default: || 0,
    codec: Some(AttachmentCodec { encode: encode_mask, decode: decode_mask }),
    copy_on_death: true,
    sync: true,
};

fn encode_mask(mask: &u16) -> Result<Compound, AttachmentError> {
    Ok([
        ("enabled".into(), Tag::Int(i32::from(mask & 511))),
        ("enabled_more".into(), Tag::Int(i32::from(mask >> SLOT))),
    ]
    .into())
}

fn decode_mask(data: &Compound) -> Result<u16, AttachmentError> {
    let first = match data.get(&"enabled".into()) {
        Some(Tag::Int(m)) if (0..512).contains(m) => *m as u16,
        _ => return Err(AttachmentError::Decode),
    };
    match data.get(&"enabled_more".into()) {
        Some(Tag::Int(m)) if (0..4).contains(m) => Ok(first | (*m as u16) << SLOT),
        _ => Ok(first),
    }
}

fn line(text: String, color: &str) -> Tag {
    let mut t = Compound::new();
    t.insert("text".into(), Tag::String(text.as_str().into()));
    t.insert("color".into(), Tag::String(color.into()));
    t.insert("italic".into(), Tag::Byte(0));
    Tag::Compound(t)
}

/// The heart's name and what it says it holds.
fn words(race: &str, held: energies::Energies, levels: u32, kappa: bool, flight: Option<(i32, i32)>) -> Compound {
    let grouped = crate::shrine::grouped;
    let (name, color) = heart_of(race);
    let mut lore = vec![
        line(format!("Virtual Experience: {} levels", grouped(u64::from(levels))), "#55A8FF"),
        line(
            match flight {
                Some((pe, max)) => format!("Point Energy: {pe}/{max}"),
                None => format!("Point Energy: {}/{}", held.points, if kappa { KAPPA_POINTS } else { POINTS }),
            },
            "#FF5555",
        ),
    ];
    if kappa {
        lore.push(line(format!("Power: {}/{} FE", grouped(held.heart_fe), grouped(KAPPA_FE)), "#55FF55"));
        lore.push(line("Your tools use 10% less power, and draw on it".into(), "gray"));
        lore.push(line("Sneak + right-click a Kappa Cell or Server, empty-handed, to fill it".into(), "gray"));
    }
    lore.push(line("Soulbound: it never leaves you".into(), "dark_gray"));
    let mut patch = Compound::new();
    patch.insert("minecraft:item_name".into(), line(name.into(), color));
    patch.insert("minecraft:lore".into(), Tag::List(lore));
    patch
}

fn is_heart(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    stack.item().id(host) == HEART
}

/// Each second: everyone's heart in its slot, saying what it holds, and nowhere else.
pub fn tick(host: &mut dyn ServerHost) {
    note_backs(host);
    for player in host.players().server_players() {
        // Not before the game has said who they are: a moment after they join.
        let Some(race) = race_of(player.uuid()) else { continue };
        let held = energies::keep_points_under(host, player.uuid(), points_cap(player.uuid()));
        let levels = crate::vexp::of(host, player.uuid()) / crate::vexp::LEVEL;
        sweep(host, player);
        let Some(mut stack) = crate::stack_of(host, HEART) else { return };
        let flight = flight_heart(host, player.uuid());
        if stack.apply_components(&words(&race, held, levels, is_kappa(player.uuid()), flight)).is_ok() {
            put(host, player, &stack);
        }
    }
}

fn put(host: &mut dyn ServerHost, player: PlayerRef, heart: &ItemStack) {
    let holder = Holder::Player(player.uuid());
    let on = ENABLED.get_existing(host, holder).ok().flatten().unwrap_or(0);
    if on & (1 << SLOT) == 0 {
        return;
    }
    let Ok(now) = ACCESSORIES.get_existing(host, holder) else { return };
    let mut items = now.unwrap_or_default();
    if items.len() < SLOTS {
        items.resize(SLOTS, None);
    }
    let wanted = Some((ItemResource::of(heart), 1));
    if items[SLOT] == wanted {
        return;
    }
    let before = std::mem::replace(&mut items[SLOT], wanted);
    if ACCESSORIES.set(host, holder, items).is_err() {
        return;
    }
    // Something else was worn there: it is handed back.
    if let Some(other) = before.and_then(|(item, count)| item.to_stack(count))
        && !is_heart(host, &other)
        && let (Some(level), Some(at)) = (player.level(host), player.entity().position(host))
    {
        crate::drop_stack(host, level, at.map(|c| c.floor() as i32), other);
    }
}

/// Takes hearts out of `player`'s inventory: the one in the slot is the only one.
fn sweep(host: &mut dyn ServerHost, player: PlayerRef) {
    for (slot, stack) in player.inventory_slots(host).unwrap_or_default() {
        if is_heart(host, &stack) {
            let _ = player.set_inventory_slot(host, slot, None);
        }
    }
}

/// Whether what joins the world is a heart on the ground, which none ever is.
pub fn strays(host: &dyn ServerHost, entity: Option<EntityRef>) -> bool {
    entity.and_then(|e| ItemEntityRef::new(e).stack(host)).is_some_and(|s| is_heart(host, &s))
}

/// Sneak + right-click on a Kappa Cell or Server with an empty hand: a kappa's heart fills.
pub fn click_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    if click.stack.is_some() || !is_kappa(click.player) {
        return None;
    }
    let player = host.player(click.player)?;
    if player.is_secondary_use_active(host) != Some(true) {
        return None;
    }
    let level = player.level(host)?;
    let block = crate::block_at(host, level, click.pos)?;
    if crate::cell::tier(&block).is_none() && block != crate::server::SERVER && block != crate::server::UPPER {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let held = energies::of(host, click.player).heart_fe;
    let room = KAPPA_FE.saturating_sub(held).min(u64::from(SIP)) as u32;
    let store = level.capability(host, &ENERGY, click.pos, None)?;
    let took = host.transaction(|host, tx| Ok::<_, ()>(store.extract(host, tx, room))).unwrap_or(0);
    let now = energies::add_heart_fe(host, click.player, u64::from(took), KAPPA_FE);
    let grouped = crate::shrine::grouped;
    crate::action_bar(host, click.player, format!("Kappa Heart: {}/{} FE", grouped(now), grouped(KAPPA_FE)));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearts_are_named_for_who_you_are() {
        for (race, heart) in [
            ("youkai,kappa,engineer", "Kappa Heart"),
            ("youkai,magician,elementalist", "Magician Heart"),
            ("human,magician,western_magician", "Magician Heart"),
            ("youkai,oni,hermit", "Oni Heart"),
            ("doll,youkai", "Artificial Heart"),
            ("fairy,ice_fairy,youkai", "Ice Fairy Heart"),
            ("human,miko", "Miko Heart"),
            ("human, living_god ,miko", "Living God Heart"),
            ("youkai", "Youkai Heart"),
            ("", "Human Heart"),
            ("onion", "Human Heart"),
            ("hourai_immortal,lunarian", "Lunarian Heart"),
            ("hourai_immortal,former_human", "Immortal Heart"),
        ] {
            assert_eq!(heart_of(race).0, heart, "{race}");
        }
        let mut tags: Vec<_> = HEARTS.iter().map(|h| h.0).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), HEARTS.len());
    }

    #[test]
    fn a_kappa_holds_a_point_less_and_works_cheaper() {
        note_race(0xF1, "youkai,kappa");
        note_race(0xF2, "youkai");
        assert_eq!((points_cap(0xF1), tool_cost(0xF1, 50), tool_cost(0xF1, 1)), (4, 45, 1));
        assert_eq!((points_cap(0xF2), tool_cost(0xF2, 50)), (5, 50));
        // Playing someone else, they are no kappa.
        note_race(0xF1, "human");
        assert_eq!(points_cap(0xF1), 5);
    }

    #[test]
    fn the_slot_is_only_used_where_curios_has_it() {
        let old: Compound = [("enabled".into(), Tag::Int(511))].into();
        assert_eq!(decode_mask(&old).unwrap() & (1 << SLOT), 0);
        for mask in [0u16, 511, 2047, 1024, 512] {
            assert_eq!(decode_mask(&encode_mask(&mask).unwrap()).unwrap(), mask);
        }
    }
}

#[cfg(test)]
mod fe_special_tests {
    use super::*;

    #[test]
    fn fe_heart_saves_more_in_flight() {
        let none: Vec<String> = vec![];
        let fe = vec![FE_SPECIAL_TAG.to_string()];
        let flying = vec![FE_SPECIAL_TAG.to_string(), HEART_ON_TAG.to_string()];
        let only_on = vec![HEART_ON_TAG.to_string()];
        assert_eq!(fe_share_of(&none), 0.0);
        assert_eq!(fe_share_of(&only_on), 0.0);
        assert!((fe_share_of(&fe) - 0.25).abs() < 1e-6);
        assert!((fe_share_of(&flying) - 0.375).abs() < 1e-6);
    }
}
