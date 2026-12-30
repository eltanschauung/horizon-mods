use super::{Game, Hand, commands::Target};
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_client::{
    effects::EffectInstance,
    lan::data::component_nbt,
    text::{Style, Text},
};
use horizon_protocol::packets::play::{self, Clientbound};
use mod_api::SoundSource;

pub const TITLE_MARKER: &str = "horizon_hugs:centered_message";

pub fn interact(game: &mut Game<'_>, conn: u32, id: i32, hand: Hand) -> Option<bool> {
    let hub = &game.lan.as_ref()?.hub;
    let sender = hub.guest(conn)?;
    if sender.is_fake() || sender.dead || sender.spectator() || !sender.sneaking {
        return None;
    }
    let recipient = hub.online_players().find(|guest| guest.entity_id == id)?;
    if recipient.conn == conn
        || recipient.is_fake()
        || recipient.dead
        || recipient.spectator()
        || !sender.placed
        || !recipient.placed
        || sender.dimension != recipient.dimension
        || !horizon_hugs::within_hug_range(sender.position, recipient.position)
        || !game
            .border
            .contains(recipient.position[0].floor(), recipient.position[2].floor())
    {
        return None;
    }
    if hand != Hand::Main {
        return Some(true);
    }

    let sender_player = game.player(sender.uuid)?;
    let recipient_player = game.player(recipient.uuid)?;
    let horizon_hugs::Hug::Accepted { regenerate } = horizon_hugs::hug(sender.uuid, recipient.uuid)
    else {
        return Some(true);
    };

    let name = |uuid, account| {
        game.character_for(uuid).map_or_else(
            || Text::literal(account),
            |character| character.display_name(),
        )
    };
    let sender_name = name(sender.uuid, &sender.name);
    let recipient_name = name(recipient.uuid, &recipient.name);
    let blue = |line| {
        Text::styled(
            line,
            Style {
                color: Some(0x5555ff),
                ..Style::default()
            },
        )
    };
    let sender_line = Text::empty()
        .append(blue("You hugged "))
        .append(recipient_name)
        .append(blue("!"));
    let recipient_line = Text::empty()
        .append(sender_name)
        .append(blue(" hugged you!"));
    let sender_target = Target::Guest(conn);
    let recipient_target = Target::Guest(recipient.conn);
    let [mut sender_pos, mut recipient_pos] = [sender.position, recipient.position];
    sender_pos[1] += sender.eye_height() + 0.2;
    recipient_pos[1] += recipient.eye_height() + 0.2;
    let level = game.entity_level(sender_player.entity());

    // Lunatic's Eirin heals whoever she hugs, every time. Not a whole number: Lunatic tells it
    // from a potion's healing, which harms Yoshika, by that.
    let healer = game.character_for(sender.uuid).is_some_and(|c| c.id == "lunatic:yagokoro_eirin");
    let healed = recipient_player.uuid();

    for (player, target, position, title) in [
        (sender_player, sender_target, sender_pos, sender_line),
        (
            recipient_player,
            recipient_target,
            recipient_pos,
            recipient_line,
        ),
    ] {
        let title = title.with_style(&Style {
            insertion: Some(TITLE_MARKER.into()),
            ..Style::default()
        });
        game.native_send(
            player.uuid(),
            Clientbound::SetTitleText(play::Text {
                text: component_nbt(&title.component()),
            }),
        );
        // The vanilla event chooses a purr sample from the cat's sound pool.
        game.player_play_sound(
            player,
            "minecraft:entity.cat.purr",
            SoundSource::Players,
            0.8,
            1.0,
        );
        if let Some(level) = level {
            game.level_send_particles(
                level,
                &ParticleOptions::simple(ParticleType::Heart),
                None,
                position,
                [0.25, 0.15, 0.25],
                0.02,
                7,
            );
        }
        if healer && player.uuid() == healed {
            game.for_player(target, |game| {
                game.apply_effect_action(horizon_client::effects::EffectAction::Heal(5.001));
                game.add_player_effect(EffectInstance::new("regeneration", 80, 2))
            });
        } else if regenerate {
            game.for_player(target, |game| {
                game.add_player_effect(EffectInstance::new("regeneration", 80, 0))
            });
        }
    }
    Some(true)
}
