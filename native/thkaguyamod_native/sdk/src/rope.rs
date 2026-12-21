//! The Plain Shimenawa Rope: used on Arcadian Dream's Onbashira Pillar, it ties the pillar into
//! the Onbashira, as Arcadian Dream's paper and lead do, and is used up (not in creative).

use mod_api::{
    BlockUpdateFlags, GameMode, Hand, HostBlockStates, HostTransaction, ItemPlace, ItemResource, PlayerRef, RightClickBlockEvent, ServerHost, SoundSource,
};

pub const ROPE: &str = "thkaguyamod:plain_shimenawa_rope";
const PILLAR: &str = "arcadiandream:onbashira_pillar";
const ONBASHIRA: &str = "arcadiandream:onbashira";

/// The hand holding the rope, if either does.
fn rope_hand(host: &mut dyn ServerHost, player: PlayerRef) -> Option<ItemPlace> {
    [Hand::Main, Hand::Off].into_iter().map(|hand| ItemPlace::PlayerHand { player: player.uuid(), hand }).find(|place| {
        place.stack(host).is_some_and(|s| s.item().id(host) == ROPE)
    })
}

/// True when the click tied a pillar: the click is then done with.
pub fn right_click_block(host: &mut dyn ServerHost, event: &RightClickBlockEvent<'_>) -> bool {
    let pos = event.click.pos;
    let Some(player) = host.player(event.click.player) else { return false };
    let Some(level) = player.level(host) else { return false };
    if level.block(host, pos).map(|b| b.id(host)).as_deref() != Some(PILLAR) {
        return false;
    }
    let Some(hand) = rope_hand(host, player) else { return false };
    let Some(mut state) = host.block_key(ONBASHIRA).and_then(|key| host.block_state_default(key)) else { return false };
    if let Some(source) = level.block_state(host, pos) {
        let states = host.block_states();
        if let Ok(Some(value)) = source.property(&states, "waterlogged")
            && let Ok(updated) = state.with(&states, "waterlogged", value)
        {
            state = updated;
        }
    }
    let creative = player.game_mode(host) == Some(GameMode::Creative);
    let Some(stack) = hand.stack(host) else { return false };
    let tied = host.transaction(|host, tx| {
        if !creative && hand.extract(host, tx, &ItemResource::of(&stack), 1) != 1 {
            return Err(());
        }
        matches!(level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true))
            .then_some(())
            .ok_or(())
    });
    if tied.is_err() {
        return false;
    }
    level.play_sound(host, "arcadiandream:block.onbashira.create", pos.map(|a| f64::from(a) + 0.5), SoundSource::Blocks, 0.8, 1.2);
    true
}
