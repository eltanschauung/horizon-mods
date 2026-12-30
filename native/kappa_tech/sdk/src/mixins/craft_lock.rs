// The Upgraded Kappa Wrench shows in no crafting grid but a kappa's.
fn craft_lock(player: u128, result: &mut Option<ItemStack>) {
    let kappa = ::mod_kappa_tech::hearts::is_kappa(player);
    if result.as_ref().is_some_and(|s| !::mod_kappa_tech::wrench::may_craft(kappa, &s.item)) {
        *result = None;
    }
}
