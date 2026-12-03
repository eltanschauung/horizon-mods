fn confirm_knockback(player: &horizon_client::motion::PlayerMotion, source: HurtSource<'_>) {
    mod_thmobs_native::confirm_knockback(player.entity_id, source.causing, source.damage_type);
}
