// Recipe Switcher's part of the engine: every crafting recipe a grid matches is found, the mod is
// asked which one to make, and the answer waits here for the hook that makes it.
use super::*;
use std::cell::RefCell;

thread_local! {
    static DECIDED: RefCell<Option<Option<(usize, ItemStack)>>> = const { RefCell::new(None) };
}

// What the grid makes: the index of the recipe in `recipes.crafting` and its result, or None.
fn decided(
    recipes: &Recipes,
    context: &LoopContext,
    grid: &[Option<ItemStack>],
    size: usize,
    width: usize,
    height: usize,
    map_scale: &dyn Fn(i32) -> Option<u8>,
) -> Option<(usize, ItemStack)> {
    let vanilla = Input::of(grid, size);
    if vanilla.is_none() && !recipes.mod_crafting {
        return None;
    }
    let input = recipes
        .mod_crafting
        .then(|| snapshot_dimensions(grid, size, width, height))
        .flatten();
    let ctx = Context {
        recipes,
        context,
        map_scale,
    };
    let mut found: Vec<(usize, Option<ItemStack>)> = Vec::new();
    for (at, (_, recipe)) in recipes.crafting.iter().enumerate() {
        let result = match recipe {
            Recipe::Mod(recipe) => input
                .as_ref()
                .and_then(|input| recipe.assemble_owned(input.clone())),
            _ => vanilla
                .as_ref()
                .and_then(|input| Recipes::assemble_if_matches(&ctx, input, recipe)),
        };
        if let Some(output) = result {
            found.push((at, output));
        }
    }
    let pick = if found.len() < 2 {
        0
    } else {
        let shown = found
            .iter()
            .map(|(at, out)| {
                let (item, count) = out
                    .as_ref()
                    .map_or((String::new(), 0), |o| (o.item.to_string(), o.count as u32));
                (recipes.crafting[*at].0.clone(), item, count)
            })
            .collect();
        ::mod_recipe_switcher::pick(shown).min(found.len() - 1)
    };
    let (at, out) = found.into_iter().nth(pick)?;
    out.map(|out| (at, out))
}

pub(crate) fn decide(
    recipes: &Recipes,
    context: &LoopContext,
    grid: &[Option<ItemStack>],
    size: usize,
    width: usize,
    height: usize,
    map_scale: &dyn Fn(i32) -> Option<u8>,
) {
    let made = decided(recipes, context, grid, size, width, height, map_scale);
    DECIDED.with(|d| *d.borrow_mut() = Some(made));
}

pub(crate) fn take() -> Option<Option<(usize, ItemStack)>> {
    DECIDED.with(|d| d.borrow_mut().take())
}
