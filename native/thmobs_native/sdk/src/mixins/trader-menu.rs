fn guard_trader_menu(
    game: &mut Game<'_>,
    index: usize,
) -> ::core::ops::ControlFlow<horizon_client::Result<bool>> {
    use horizon_client::{
        items::ItemStack,
        merchant::{ItemCost, MerchantOffer},
    };
    let mob = &mut game.mobs[index];
    let kind = mob
        .kind
        .id
        .strip_prefix("minecraft:")
        .unwrap_or(&mob.kind.id);
    if kind == "thmobs:rinnosuke" {
        // Fill missing offers on first interaction, including traders saved during the regression.
        let trade = mob.extra.trade.get_or_insert_default();
        if trade.offers.is_empty() {
            trade.offers.push(MerchantOffer {
                base_cost_a: ItemCost {
                    stack: ItemStack::new("minecraft:gold_ingot", 1),
                },
                cost_b: None,
                result: ItemStack::new("minecraft:ender_pearl", 1),
                uses: 0,
                max_uses: 9999,
                reward_exp: false,
                special_price_diff: 0,
                demand: 0,
                price_multiplier: 0.0,
                xp: 0,
            });
        }
        trade.unset = false;
    } else if kind.starts_with("thmobs:") {
        return ::core::ops::ControlFlow::Break(Ok(false));
    }
    ::core::ops::ControlFlow::Continue(())
}
