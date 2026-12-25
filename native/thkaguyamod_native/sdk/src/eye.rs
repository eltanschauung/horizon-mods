//! Koishi's Closed 3rd Eye, worn on the belt (Curios' slot): nobody's locator bar or minimap shows
//! its wearer, their own locator bar gives way to the experience bar, their name tag isn't drawn
//! over their head, and their deaths aren't told in chat. Until 0.10.0 it was the 3rd Eye's; one of those still worn
//! hides its wearer too, and one carried turns into a Closed 3rd Eye (`turn_eye`).
//!
//! The game has no hook for the locator bar or the death message, so the mixins in `mixins/` ask
//! here who wears one. The name tag is the client's: the server tells each player which entities
//! wear one (`WEARERS_PAYLOAD`), and `render_name_tag` leaves their tags out.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{AttachmentType, Holder, HostTransaction, ITEM_STACKS, ItemResource, ServerHost, StackList};

const EYE: &str = "thkaguyamod:closed_third_eye";
/// To every client: the entity ids of the players who wear one, one a line.
pub const WEARERS_PAYLOAD: &str = "thkaguyamod_native:eye_wearers";
/// The 3rd Eye, which hid its wearer before the Closed 3rd Eye did.
pub(crate) const OLD_EYE: &str = "thkaguyamod:third_eye";

/// Curios Horizon's own attachment, with the same schema: what each player wears, by slot.
static ACCESSORIES: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "curios_horizon",
    name: "accessories",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: true,
    sync: true,
};

static WEARERS: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Mutex::default);

/// How a dying wearer's team was before their death message was held back.
#[derive(Debug, PartialEq)]
pub struct Held {
    pub player: String,
    /// The team they are on and its death message visibility, as a place in `Visibility::ALL`.
    /// None: they were on none, and were put on [`UNSEEN`].
    pub team: Option<(String, usize)>,
}

/// The team a wearer who has none is on while their death is told. No client hears of it.
pub const UNSEEN: &str = "thkaguyamod_unseen";

/// Whether the locator bar is being worked out with the wearers hidden.
static HIDING: AtomicBool = AtomicBool::new(false);

static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// Each server tick: who wears the eye. Only a belt slot takes it (`curios:belt`), so any slot
/// that holds one counts, should Curios ever have more of them.
pub(crate) fn tick(host: &mut dyn ServerHost) {
    let mut now = HashSet::new();
    let mut ids = Vec::new();
    let players = host.players().server_players();
    for player in &players {
        let Ok(Some(worn)) = ACCESSORIES.get_existing(host, Holder::Player(player.uuid())) else {
            continue;
        };
        if worn.iter().flatten().any(|(item, _)| matches!(item.item().id(host).as_str(), EYE | OLD_EYE)) {
            now.insert(player.uuid());
            ids.push(player.entity().id());
        }
    }
    *WEARERS.lock().unwrap() = now;
    ids.sort_unstable();
    let bytes = encode_ids(&ids);
    let mut sent = SENT.lock().unwrap();
    sent.retain(|uuid, _| players.iter().any(|p| p.uuid() == *uuid));
    for player in players {
        // Told only when it changes; a player never told of any hears nothing until there is one.
        if sent.get(&player.uuid()).map_or(!ids.is_empty(), |told| *told != bytes) {
            let _ = player.send_payload(host, &mod_api::PayloadId(WEARERS_PAYLOAD.into()), mod_api::PayloadBytes(bytes.clone()));
            sent.insert(player.uuid(), bytes.clone());
        }
    }
}

/// What each player was last told of who wears one.
static SENT: LazyLock<Mutex<std::collections::HashMap<u128, Vec<u8>>>> = LazyLock::new(Mutex::default);

fn encode_ids(ids: &[u32]) -> Vec<u8> {
    ids.iter().map(|id| format!("{id}\n")).collect::<String>().into_bytes()
}

fn decode_ids(bytes: &[u8]) -> Option<HashSet<u32>> {
    std::str::from_utf8(bytes).ok()?.lines().take(4096).map(|l| l.parse().ok()).collect()
}

/// On the client: the entities whose name tags aren't drawn.
static UNTAGGED: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Mutex::default);

pub fn receive_wearers(bytes: &[u8]) {
    if let Some(ids) = decode_ids(bytes) {
        *UNTAGGED.lock().unwrap() = ids;
    }
}

/// Whether the client leaves out entity `id`'s name tag.
pub fn untagged(id: u32) -> bool {
    UNTAGGED.lock().unwrap().contains(&id)
}

/// On the client: the entities that wear one, left off the minimap as well.
pub fn untagged_ids() -> HashSet<u32> {
    UNTAGGED.lock().unwrap().clone()
}

/// Whether the HUD is being drawn with the wearers left off the minimap.
static UNMAPPING: AtomicBool = AtomicBool::new(false);

/// True when the wearers aren't left off the minimap yet.
pub fn start_unmapping() -> bool {
    !UNMAPPING.swap(true, Ordering::Relaxed)
}

pub fn stop_unmapping() {
    UNMAPPING.store(false, Ordering::Relaxed);
}

pub(crate) fn forget() {
    WEARERS.lock().unwrap().clear();
    SENT.lock().unwrap().clear();
    HIDING.store(false, Ordering::Relaxed);
    *HELD.lock().unwrap() = None;
}

/// Whether `player` wears the eye.
pub fn worn_by(player: u128) -> bool {
    WEARERS.lock().unwrap().contains(&player)
}

/// True when there are wearers to hide and they aren't hidden yet.
pub fn start_hiding() -> bool {
    !WEARERS.lock().unwrap().is_empty() && !HIDING.swap(true, Ordering::Relaxed)
}

pub fn stop_hiding() {
    HIDING.store(false, Ordering::Relaxed);
}

pub fn hold(held: Held) {
    *HELD.lock().unwrap() = Some(held);
}

/// What is to be put back, once.
pub fn release() -> Option<Held> {
    HELD.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_wearers_are_hidden_and_a_team_is_put_back_once() {
        hold(Held { player: "Koishi".into(), team: Some(("red".into(), 0)) });
        assert_eq!(release().unwrap().team, Some(("red".into(), 0)));
        assert_eq!(release(), None);

        WEARERS.lock().unwrap().insert(7);
        assert!(worn_by(7) && !worn_by(8));
        assert!(start_hiding() && !start_hiding());
        stop_hiding();
        forget();
        assert!(!worn_by(7) && !start_hiding());
    }

    #[test]
    fn the_client_hears_whose_tags_to_leave_out() {
        receive_wearers(&encode_ids(&[3, 41]));
        assert!(untagged(3) && untagged(41) && !untagged(4));
        assert_eq!(untagged_ids().len(), 2);
        assert!(start_unmapping() && !start_unmapping());
        stop_unmapping();
        receive_wearers(&encode_ids(&[]));
        assert!(!untagged(3) && untagged_ids().is_empty());
        assert_eq!(decode_ids(b"x\n"), None);
    }
}

/// A 3rd Eye a player carries in `slot`: made a Closed 3rd Eye, as many of them.
pub(crate) fn turn_eye(host: &mut dyn ServerHost, slot: i32) {
    let Some(player) = host.players().acting_player() else { return };
    let place = mod_api::ItemPlace::PlayerSlot { player: player.uuid(), slot };
    if place.stack(host).is_none_or(|s| s.item().id(host) != OLD_EYE) {
        return;
    }
    let Some(key) = mod_api::Identifier::parse(EYE).ok().and_then(|id| host.item_key(&id)) else { return };
    let closed = ItemResource::of(&mod_api::ItemStack::of(key));
    let count = place.amount(host);
    let _ = host.transaction(|host, tx| if place.exchange(host, tx, &closed, count) == count { Ok(()) } else { Err(()) });
}
