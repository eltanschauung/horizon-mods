// The same in the grid of whoever plays alone or hosts.
fn craft_own(found: Option<(String, ItemStack)>, game: &crate::game::Game<'_>) -> Option<(String, ItemStack)> {
    let acting = game.lan_acting_uuid.and_then(|u| game.character_for(u));
    let character = if game.lan_acting_uuid.is_some() { acting } else { game.character.as_ref() };
    let kappa = character.is_some_and(|c| c.race.split(',').any(|t| t.trim().eq_ignore_ascii_case("kappa")));
    found.filter(|(_, s)| ::mod_kappa_tech::wrench::may_craft(kappa, &s.item))
}
