//! The PE Apple: eaten, it turns 3 levels of VEXP into PE for the eater's heart in Gensokyo
//! Flight: 3 PE for the smallest heart (12 PE), more for bigger ones in step with their size. It is
//! refused to anyone with less than 3 VEXP. The apples eaten are counted with the player as
//! `kappa_tech:pe_apple`, a compound with the one int `apples`, which Gensokyo Flight takes into
//! the heart. Rare in structure chests, rarer than diamonds.
//!
//! The Doll Charger keeps the PE it takes from a heart (Gensokyo Flight counts it with the player
//! as `kappa_tech:charger_toll`, a compound with the one int `pe`): it goes into the charger the
//! player stands on, which shows it and gives it to the dolls it charges.

use mod_api::serde_json::{Value, json};
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost, Text};

use crate::vexp;

pub const PE_APPLE: &str = "kappa_tech:pe_apple";
/// The VEXP levels one costs.
pub const COST: u32 = 3;

static OWED: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "pe_apple",
    default: || 0,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

fn encode(pe: &i32) -> Result<Compound, AttachmentError> {
    Ok([("apples".into(), mod_api::Tag::Int(*pe))].into())
}

fn decode(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"apples".into()) {
        Some(mod_api::Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

/// Whether `player` may start eating one: else they are told what it needs.
pub fn may_eat(host: &mut dyn ServerHost, player: u128) -> bool {
    if vexp::of(host, player) >= COST * vexp::LEVEL {
        return true;
    }
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal("You need 3 VEXP to eat a PE Apple"));
    }
    false
}

/// One eaten: 3 VEXP taken, one more apple for the heart. In creative, whose heart is always full,
/// it gives nothing to keep.
pub fn eaten(host: &mut dyn ServerHost, player: u128) {
    if host.player(player).is_some_and(|p| matches!(p.game_mode(host), Some(mod_api::GameMode::Creative))) {
        return;
    }
    if !vexp::take(host, player, COST * vexp::LEVEL) {
        return;
    }
    let owed = OWED.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or(0);
    let _ = OWED.set(host, Holder::Player(player), owed.saturating_add(1));
}

/// PE given by command, waiting for Gensokyo Flight to put it in the heart.
static GIFT: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "pe_gift",
    default: || 0,
    codec: Some(AttachmentCodec { encode: encode_toll, decode: decode_toll }),
    copy_on_death: true,
    sync: false,
};

/// `pe` more for `player`'s heart, by command: whether it was put by.
pub fn gift(host: &mut dyn ServerHost, player: u128, pe: i32) -> bool {
    let owed = GIFT.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or(0);
    GIFT.set(host, Holder::Player(player), owed.saturating_add(pe.max(0))).is_ok()
}

static TOLL: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "charger_toll",
    default: || 0,
    codec: Some(AttachmentCodec { encode: encode_toll, decode: decode_toll }),
    copy_on_death: true,
    sync: false,
};

fn encode_toll(pe: &i32) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), mod_api::Tag::Int(*pe))].into())
}

fn decode_toll(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"pe".into()) {
        Some(mod_api::Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

static ASKS: AttachmentType<(i32, i32)> = AttachmentType {
    namespace: "kappa_tech",
    name: "charger_pe",
    default: || (0, 0),
    codec: Some(AttachmentCodec { encode: encode_ask, decode: decode_ask }),
    copy_on_death: false,
    sync: false,
};

fn encode_ask(a: &(i32, i32)) -> Result<Compound, AttachmentError> {
    Ok([("want".into(), mod_api::Tag::Int(a.0)), ("given".into(), mod_api::Tag::Int(a.1))].into())
}

fn decode_ask(data: &Compound) -> Result<(i32, i32), AttachmentError> {
    match (data.get(&"want".into()), data.get(&"given".into())) {
        (Some(mod_api::Tag::Int(w)), Some(mod_api::Tag::Int(g))) => Ok((*w, *g)),
        _ => Err(AttachmentError::Decode),
    }
}

/// Dolls on a charger that holds PE ask for it (Alice Dolls asks on `kappa_tech:charger_pe` with
/// them, ints `want` and `given`): each is given what it asks, while the store lasts.
pub fn feed_dolls(host: &mut dyn ServerHost) {
    let stores: Vec<(String, [i32; 3], u32)> = crate::with_store(host, |s| {
        let v = s.machines.iter().filter(|m| m.kind == crate::machines::Kind::Charger && m.steam > 0).map(|m| (m.dimension.clone(), m.pos, m.steam)).collect();
        (v, false)
    })
    .unwrap_or_default();
    for (dimension, pos, mut have) in stores {
        let Some(level) = host.level(&dimension) else { continue };
        let mut gave = 0;
        for e in level.all_entities(host).unwrap_or_default() {
            if have == 0 {
                break;
            }
            let Some(at) = e.position(host) else { continue };
            let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
            if !(feet[0] == pos[0] && feet[2] == pos[2] && (feet[1] == pos[1] || feet[1] == pos[1] + 1)) {
                continue;
            }
            let holder = Holder::Entity(e.id());
            let Some((want, given)) = ASKS.get_existing(host, holder).ok().flatten() else { continue };
            if want <= 0 || given > 0 {
                continue;
            }
            let give = (want as u32).min(have);
            if ASKS.set(host, holder, (0, give as i32)).is_ok() {
                have -= give;
                gave += give;
            }
        }
        if gave > 0 {
            crate::with_store(host, |s| match s.find(&dimension, pos) {
                Some(i) => {
                    let m = &mut s.machines[i];
                    m.steam = m.steam.saturating_sub(gave);
                    ((), true)
                }
                None => ((), false),
            });
        }
    }
}

/// The PE a charger holds at most.
pub const CHARGER_PE_MAX: u32 = crate::machines::STEAM_MAX;

/// PE taken from hearts goes into the charger each player stands on (or the nearest within a
/// block of their feet). It waits with them until they are by one.
pub fn deliver_tolls(host: &mut dyn ServerHost) {
    for p in host.players().server_players() {
        let uuid = p.uuid();
        let toll = TOLL.get_existing(host, Holder::Player(uuid)).ok().flatten().unwrap_or(0);
        if toll <= 0 {
            continue;
        }
        let (Some(at), Some(level)) = (p.entity().position(host), p.level(host)) else { continue };
        let dimension = level.dimension_id();
        let feet = [at[0].floor() as i32, (at[1] - 0.01).floor() as i32, at[2].floor() as i32];
        let mut spots = Vec::new();
        for dy in [0, 1, -1] {
            for dx in [0, 1, -1] {
                for dz in [0, 1, -1] {
                    spots.push([feet[0] + dx, feet[1] + dy, feet[2] + dz]);
                }
            }
        }
        let given = crate::with_store(host, |s| {
            for pos in &spots {
                if let Some(i) = s.find(&dimension, *pos)
                    && s.machines[i].kind == crate::machines::Kind::Charger
                {
                    let m = &mut s.machines[i];
                    m.steam = m.steam.saturating_add(toll as u32).min(CHARGER_PE_MAX);
                    return (true, true);
                }
            }
            (false, false)
        });
        if given == Some(true) {
            let _ = TOLL.set(host, Holder::Player(uuid), 0);
        }
    }
}

/// The structure chests one may turn up in.
pub const CHESTS: &[&str] = &[
    "minecraft:chests/simple_dungeon",
    "minecraft:chests/abandoned_mineshaft",
    "minecraft:chests/desert_pyramid",
    "minecraft:chests/jungle_temple",
    "minecraft:chests/stronghold_corridor",
    "minecraft:chests/stronghold_crossing",
    "minecraft:chests/woodland_mansion",
    "minecraft:chests/ancient_city",
    "minecraft:chests/bastion_treasure",
    "minecraft:chests/end_city_treasure",
    "minecraft:chests/buried_treasure",
    "minecraft:chests/shipwreck_treasure",
    "minecraft:chests/ruined_portal",
    "minecraft:chests/pillager_outpost",
];

/// One chest in 40 (2.5%): rarer than diamonds in any of them.
pub const CHANCE: (u32, u32) = (1, 39);

/// Adds the apple's own pool to loot table `id`, when it is a structure chest.
pub fn add_loot(id: &str, table: &mut Value) {
    if !CHESTS.contains(&id) {
        return;
    }
    let pool = json!({
        "rolls": 1,
        "entries": [
            {"type": "minecraft:item", "name": PE_APPLE, "weight": CHANCE.0},
            {"type": "minecraft:empty", "weight": CHANCE.1}
        ]
    });
    match table.get_mut("pools").and_then(Value::as_array_mut) {
        Some(pools) => pools.push(pool),
        None => {
            if let Some(t) = table.as_object_mut() {
                t.insert("pools".into(), json!([pool]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_chests_rarely_hold_one() {
        let mut table = json!({"type": "minecraft:chest", "pools": [{"rolls": 1, "entries": []}]});
        add_loot("minecraft:chests/simple_dungeon", &mut table);
        assert_eq!(table["pools"].as_array().unwrap().len(), 2);
        let mut village = json!({"pools": []});
        add_loot("minecraft:chests/village/village_plains_house", &mut village);
        assert!(village["pools"].as_array().unwrap().is_empty());
        assert!(f64::from(CHANCE.0) / f64::from(CHANCE.0 + CHANCE.1) < 0.05, "rarer than diamonds");
    }
}
