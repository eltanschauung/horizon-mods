// Every recipe the grid matches is found and the one to make decided, before the game looks.
fn find_every_match(
    recipes: &Recipes,
    context: &LoopContext,
    grid: &[Option<ItemStack>],
    size: usize,
    width: usize,
    height: usize,
    map_scale: &dyn Fn(i32) -> Option<u8>,
) {
    crate::crafting::mod_kinds::recipe_switcher::decide(recipes, context, grid, size, width, height, map_scale);
}
