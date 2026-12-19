//! The 3rd Eye, worn on the belt (Curios' slot): nobody's locator bar shows its wearer, and their
//! deaths aren't told in chat.
//!
//! The game has no hook for either, so the mixins in `mixins/` ask here who wears one.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{AttachmentType, Holder, ITEM_STACKS, ItemResource, ServerHost, StackList};

const EYE: &str = "thkaguyamod:third_eye";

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
    for player in host.players().server_players() {
        let Ok(Some(worn)) = ACCESSORIES.get_existing(host, Holder::Player(player.uuid())) else {
            continue;
        };
        if worn.iter().flatten().any(|(item, _)| item.item().id(host) == EYE) {
            now.insert(player.uuid());
        }
    }
    *WEARERS.lock().unwrap() = now;
}

pub(crate) fn forget() {
    WEARERS.lock().unwrap().clear();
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
}
