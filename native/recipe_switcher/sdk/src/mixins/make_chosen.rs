// The grid makes the recipe decided just before, in place of the first the game would find.
fn make_the_chosen_one(recipes: &Recipes) -> ::core::ops::ControlFlow<Option<(&str, ItemStack)>> {
    match crate::crafting::mod_kinds::recipe_switcher::take() {
        Some(made) => ::core::ops::ControlFlow::Break(
            made.and_then(|(at, out)| recipes.crafting.get(at).map(|(id, _)| (id.as_str(), out))),
        ),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
