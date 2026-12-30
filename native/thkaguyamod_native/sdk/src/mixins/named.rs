// And its name with the letters shuffled.
fn named(game: &crate::game::Game<'_>, stack: &ItemStack) -> ::core::ops::ControlFlow<String> {
    if !::mod_thkaguyamod_native::nue::naming() {
        return ::core::ops::ControlFlow::Continue(());
    }
    ::core::ops::ControlFlow::Break(::mod_thkaguyamod_native::nue::name(game.stack_hover_name(stack)))
}
