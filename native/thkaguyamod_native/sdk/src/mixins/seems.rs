// A player Nue's seeds hit sees another item in place of each, for as long as it lasts.
fn seems(
    game: &Game<'_>,
    stack: &ItemStack,
    display: DisplayContext,
    owner: Option<&OwnerState>,
    seed: i32,
    hand: CitHand,
) -> ::core::ops::ControlFlow<ItemRenderState> {
    let Some(other) = ::mod_thkaguyamod_native::nue::seems(&stack.item) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let other = ItemStack::new(&other, 1);
    let state = game.resolve_item_in_hand(&other, display, owner, seed, hand);
    ::mod_thkaguyamod_native::nue::looked();
    ::core::ops::ControlFlow::Break(state)
}
