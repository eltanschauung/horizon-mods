// Just Enough Items for Horizon: the game's items and recipes as JEI shows them,
// read through Horizon's mod API: every item (with the creative inventory's
// variants: potions, enchanted books...), every recipe of every recipe type
// (`recipes_of_type`), the recipes JEI makes up itself (fuels, composting, the
// anvil, the grindstone, brewing, tipped arrows, shields, rockets), other mods'
// categories (`api`) and a tab for every recipe type no mod describes
// (`fallback`). Made once a world, again when the recipes, the language or a
// mod's categories change.
use crate::api::{self, CategorySpec, StackSpec};
use crate::fallback;
use crate::glue::{self, russian};
use crate::runtime::{self as jei, Category, Index, Recipe, Stack};
use crate::stacks;
use mod_api::serde_json::Value;
use mod_api::{ClientHost, Identifier, ItemKey, ItemResource, ItemStack, Recipe as GameRecipe, RecipeRule, RecipeTemplate};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One ingredient: an item with its components (count and damage aside).
pub struct Ingredient {
    pub stack: ItemStack,
    /// The item as `/give` writes it: `minecraft:potion[...]`.
    pub key: String,
    pub namespace: String,
    pub lower_name: String,
    pub lower_id: String,
    pub lower_mod: String,
    /// The namespace, and the installed mod's own id when it differs
    /// (`farmersdelight farmersdelightaddons`): what `@` matches besides the name.
    pub mod_ids: String,
    pub tags: Vec<String>,
    pub max_stack: u32,
}

/// What the recipes screen draws of another mod's category beside its recipes.
#[derive(Clone, Default)]
pub struct NativeInfo {
    pub layout: Option<crate::api::Layout>,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Its recipes' size: the largest of them.
    pub width: f32,
    pub height: f32,
    /// The tab's icon when it has no station (a recipe type no mod describes
    /// shows its first result).
    pub icon: Option<u32>,
}

/// What the tables were made from: made again when it moves.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Signature {
    pub language: String,
    pub categories: u64,
    pub recipes: u64,
}

pub struct Data {
    pub signature: Signature,
    pub ingredients: Vec<Ingredient>,
    by_key: HashMap<String, u32>,
    /// The ingredient list's order: the items in registry order, each with its
    /// creative inventory variants.
    pub list: Vec<u32>,
    pub index: Index,
    natives: Vec<NativeInfo>,
    /// Each ingredient's tooltip below its name, lowercased; made the first
    /// time a search reads tooltips.
    pub tooltips: Option<Vec<String>>,
}

impl Ingredient {
    pub fn tags(&self) -> &[String] {
        &self.tags
    }
}

impl Data {
    pub fn ingredient(&self, id: u32) -> Option<&Ingredient> {
        self.ingredients.get(id as usize)
    }
    pub fn ingredient_by_key(&self, key: &str) -> Option<u32> {
        self.by_key.get(key).copied()
    }
    pub fn id_of(&self, host: &dyn ClientHost, stack: &ItemStack) -> Option<u32> {
        self.ingredient_by_key(&plain_key(host, stack))
    }
    /// A recipe stack as the game draws it.
    pub fn stack(&self, s: Stack) -> Option<ItemStack> {
        let mut stack = self.ingredient(s.id)?.stack.clone();
        let _ = stack.set_count(s.count.max(1));
        if s.damage > 0 {
            stack.set_damage(s.damage);
        }
        Some(stack)
    }
    /// Another mod's category, by its place.
    pub fn native(&self, c: Category) -> Option<&NativeInfo> {
        let Category::Native(n) = c else { return None };
        self.natives.get(usize::from(n))
    }
}

/// A stack's key with its count and damage aside.
pub fn plain_key(host: &dyn ClientHost, stack: &ItemStack) -> String {
    stacks::key_of(host, &plain(stack))
}

/// One of the stack's item with its components, its damage left to the item's
/// default (`clear_damage` would record a removal of it instead).
fn plain(stack: &ItemStack) -> ItemStack {
    let mut p = ItemStack::of(stack.item());
    if let Some(c) = stack.components() {
        let mut patch = c.as_nbt().clone();
        patch.remove(&"minecraft:damage".into());
        patch.remove(&"!minecraft:damage".into());
        if !patch.is_empty() {
            let _ = p.set_components(patch);
        }
    }
    p
}

fn item_id(host: &dyn ClientHost, id: &str) -> Option<ItemKey> {
    Identifier::parse(id).ok().and_then(|i| host.item_key(&i))
}

/// A native category's recipes are at most this wide (their lines are cut to it).
pub const MAX_NATIVE_WIDTH: f32 = 220.0;
/// The room a recipe's chart takes under its text: the bars, a gap over them and the heights under them.
pub const CHART_HEIGHT: f32 = 50.0;
pub const CHART_WIDTH: f32 = 160.0;

struct Builder<'a> {
    host: &'a dyn ClientHost,
    ingredients: Vec<Ingredient>,
    by_key: HashMap<String, u32>,
    tags: HashMap<String, Vec<String>>,
    /// Keys the game couldn't read, so they are tried once.
    unreadable: HashSet<String>,
    /// Ingredient JSON read once each.
    ingredient_cache: HashMap<String, Vec<u32>>,
}

impl Builder<'_> {
    /// The ingredient of `stack`, made when new.
    fn id(&mut self, stack: &ItemStack) -> u32 {
        let stack = plain(stack);
        let key = stacks::key_of(self.host, &stack);
        if let Some(&id) = self.by_key.get(&key) {
            return id;
        }
        let host = self.host;
        let id_text = stack.item().id(host);
        let namespace = id_text.split(':').next().unwrap_or("minecraft").to_owned();
        let max_stack = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
        let ingredient = Ingredient {
            lower_name: host.hover_name(&stack).to_lowercase(),
            lower_id: id_text.to_lowercase(),
            lower_mod: glue::mod_name(&namespace).to_lowercase(),
            mod_ids: match glue::installed_mod_id(&namespace) {
                Some(id) if id != namespace => format!("{namespace} {}", id.to_lowercase()),
                _ => namespace.clone(),
            },
            tags: self.tags.get(&id_text).cloned().unwrap_or_default(),
            max_stack,
            stack,
            key: key.clone(),
            namespace,
        };
        let id = self.ingredients.len() as u32;
        self.ingredients.push(ingredient);
        self.by_key.insert(key, id);
        id
    }

    /// The ingredient a `/give`-syntax key names (`minecraft:stone`,
    /// `minecraft:potion[...]`), made when new; None when the game can't read it.
    fn key(&mut self, key: &str) -> Option<u32> {
        if let Some(&id) = self.by_key.get(key) {
            return Some(id);
        }
        if self.unreadable.contains(key) {
            return None;
        }
        match stacks::stack_of(self.host, key) {
            Some(stack) => Some(self.id(&stack)),
            None => {
                self.unreadable.insert(key.to_owned());
                None
            }
        }
    }

    fn item(&mut self, id: &str) -> Option<u32> {
        let key = item_id(self.host, id)?;
        Some(self.id(&ItemStack::of(key)))
    }

    /// The stacks of a slot another mod names: keys, `#tags` expanded.
    fn spec(&mut self, s: &StackSpec) -> Vec<Stack> {
        if let Some(tag) = s.key.strip_prefix('#') {
            let names = Value::String(format!("#{tag}"));
            return fallback::ingredient_items(self.host, &names)
                .iter()
                .filter_map(|i| self.item(i))
                .map(|id| Stack { id, count: s.count.max(1), damage: 0 })
                .collect();
        }
        let Some(id) = self.key(&s.key) else { return Vec::new() };
        let damage = self.ingredients[id as usize].stack.damage();
        vec![Stack { id, count: s.count.max(1), damage }]
    }

    /// An ingredient's items, in its display order.
    fn ingredient(&mut self, ing: &mod_api::Ingredient) -> Vec<Stack> {
        ing.order.iter().filter_map(|i| self.item(i)).map(Stack::one).collect()
    }

    /// An ingredient from recipe JSON (a pattern key's value), read once.
    fn ingredient_json(&mut self, v: &Value) -> Vec<Stack> {
        let text = v.to_string();
        if let Some(ids) = self.ingredient_cache.get(&text) {
            return ids.iter().map(|&id| Stack::one(id)).collect();
        }
        let ids: Vec<u32> = match self.host.recipe_ingredient(&text) {
            Ok(Some(ing)) => ing.order.iter().filter_map(|i| self.item(i)).collect(),
            _ => Vec::new(),
        };
        let out = ids.iter().map(|&id| Stack::one(id)).collect();
        self.ingredient_cache.insert(text, ids);
        out
    }

    fn result(&mut self, stack: &ItemStack) -> Stack {
        Stack { id: self.id(stack), count: stack.count().max(1), damage: stack.damage() }
    }

    /// A rule's result template on its input's item.
    fn template(&mut self, t: &RecipeTemplate, input: Option<&str>) -> Option<Stack> {
        let item = t.item.as_deref().or(input)?;
        let mut key = item.to_owned();
        if let Some(mod_api::Tag::Compound(c)) = &t.components
            && !c.is_empty()
        {
            let parts: Vec<String> = c.iter().map(|(k, v)| format!("{}={}", k.to_string_lossy(), stacks::snbt(v))).collect();
            key = format!("{item}[{}]", parts.join(","));
        }
        let id = self.key(&key).or_else(|| self.item(item))?;
        Some(Stack { id, count: t.count.max(1), damage: 0 })
    }
}

/// Every recipe type's recipes, vanilla's and the mods' alike: the recipe type
/// registry's (which holds vanilla's), and every type the server sent
/// (`recipes_received`: the types the server's mods have it send, a mod's own
/// among them). Horizon's API lists no recipe type a mod declares by itself.
fn all_recipes(host: &dyn ClientHost) -> Vec<(String, Arc<[GameRecipe]>)> {
    let mut types: Vec<String> = host
        .registry_entries("minecraft:recipe_type")
        .unwrap_or_default()
        .iter()
        .map(|i| i.to_string())
        .chain(glue::received_types())
        .collect();
    types.sort();
    types.dedup();
    types.into_iter().map(|t| {
        let list = host.recipes_of_type(&t);
        (t, list)
    }).collect()
}

/// The item tags the recipes name (`#minecraft:logs`, `{"tag": ..}`), by item.
fn item_tags(host: &dyn ClientHost, recipes: &[(String, Arc<[GameRecipe]>)]) -> HashMap<String, Vec<String>> {
    fn scan(v: &Value, out: &mut HashSet<String>) {
        match v {
            Value::String(s) if s.starts_with('#') && s.len() > 1 => {
                out.insert(s[1..].to_owned());
            }
            Value::Array(a) => a.iter().for_each(|e| scan(e, out)),
            Value::Object(o) => {
                if let Some(t) = o.get("tag").and_then(Value::as_str) {
                    out.insert(t.trim_start_matches('#').to_owned());
                }
                o.values().for_each(|e| scan(e, out));
            }
            _ => {}
        }
    }
    let mut names = HashSet::new();
    for (_, list) in recipes {
        for r in list.iter() {
            scan(&r.json, &mut names);
        }
    }
    let mut names: Vec<String> = names.into_iter().map(|n| if n.contains(':') { n } else { format!("minecraft:{n}") }).collect();
    names.sort();
    names.dedup();
    let tags = host.tags();
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for name in names {
        let Some(key) = Identifier::parse(&name).ok().and_then(|i| tags.key(&i)) else { continue };
        for item in tags.items(key).unwrap_or_default() {
            out.entry(item.id(host)).or_default().push(name.clone());
        }
    }
    out
}

/// The creative inventory's variants of an item, in its order (each potion,
/// enchanted book level, goat horn, rocket flight and ominous bottle), as
/// `/give` keys; None when the item shows as it is.
fn variants(host: &dyn ClientHost, id: &str, potions: &[String], enchantments: &[mod_api::EnchantmentInfo]) -> Option<Vec<String>> {
    match id {
        "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion" | "minecraft:tipped_arrow" => {
            Some(potions.iter().map(|p| format!("{id}[minecraft:potion_contents={{potion:\"{p}\"}}]")).collect())
        }
        "minecraft:enchanted_book" => Some(
            enchantments
                .iter()
                .flat_map(|e| (1..=e.max_level.max(1)).map(move |l| format!("{id}[minecraft:stored_enchantments={{\"{}\":{l}}}]", e.id)))
                .collect(),
        ),
        "minecraft:goat_horn" => Some(
            host.registry_entries("minecraft:instrument")
                .unwrap_or_default()
                .iter()
                .map(|i| format!("{id}[minecraft:instrument=\"{i}\"]"))
                .collect(),
        ),
        "minecraft:firework_rocket" => Some(
            std::iter::once(id.to_owned())
                .chain((1..=3).map(|f| format!("{id}[minecraft:fireworks={{flight_duration:{f}b}}]")))
                .collect(),
        ),
        "minecraft:ominous_bottle" => Some((0..=4).map(|a| format!("{id}[minecraft:ominous_bottle_amplifier={a}]")).collect()),
        _ => None,
    }
}

/// Makes the tables.
pub fn build(host: &dyn ClientHost, signature: Signature) -> Data {
    let recipes = all_recipes(host);
    let mut b = Builder {
        host,
        ingredients: Vec::new(),
        by_key: HashMap::new(),
        tags: item_tags(host, &recipes),
        unreadable: HashSet::new(),
        ingredient_cache: HashMap::new(),
    };
    let ru = russian(host);

    // The list: every item in registry order, each with its variants.
    let mut potions: Vec<String> = host.registry_entries("minecraft:potion").unwrap_or_default().iter().map(|i| i.to_string()).collect();
    potions.sort_by_key(|p| vanilla_potion_order(p));
    let enchantments = host.enchantments();
    let mut list = Vec::new();
    let mut listed = HashSet::new();
    // What mods ask recipe viewers to leave out (the tag JEI reads on NeoForge and Fabric).
    let tags = host.tags();
    let hidden: HashSet<String> = Identifier::parse("c:hidden_from_recipe_viewers")
        .ok()
        .and_then(|i| tags.key(&i))
        .and_then(|k| tags.items(k))
        .into_iter()
        .flatten()
        .map(|i| i.id(host))
        .collect();
    for key in host.item_keys() {
        let id = key.id(host);
        if id == "minecraft:air" || hidden.contains(&id) {
            continue;
        }
        let ids: Vec<u32> = match variants(host, &id, &potions, &enchantments) {
            Some(keys) => keys.iter().filter_map(|k| b.key(k)).collect(),
            None => vec![b.id(&ItemStack::of(key))],
        };
        for i in ids {
            if listed.insert(i) {
                list.push(i);
            }
        }
    }

    // The game's recipes.
    let mut out: Vec<Recipe> = Vec::new();
    let mut custom: Vec<(String, Arc<[GameRecipe]>)> = Vec::new();
    let mut transmutes = HashSet::new();
    for (kind, list) in &recipes {
        let category = match kind.as_str() {
            "minecraft:crafting" => Some(Category::Crafting),
            "minecraft:smelting" => Some(Category::Smelting),
            "minecraft:blasting" => Some(Category::Blasting),
            "minecraft:smoking" => Some(Category::Smoking),
            "minecraft:campfire_cooking" => Some(Category::Campfire),
            "minecraft:stonecutting" => Some(Category::Stonecutting),
            "minecraft:smithing" => Some(Category::Smithing),
            // Brewing has its own reader below.
            "minecraft:brewing" => continue,
            _ => None,
        };
        let Some(category) = category else {
            if !kind.starts_with("minecraft:") {
                custom.push((kind.clone(), list.clone()));
            }
            continue;
        };
        for r in list.iter() {
            if let Some(recipe) = game_recipe(&mut b, category, r, &mut transmutes) {
                out.push(recipe);
            }
        }
    }
    extra_recipes(&mut b, &list, &mut out);
    let listed_stacks: Vec<(u32, ItemStack)> = list.iter().map(|&id| (id, b.ingredients[id as usize].stack.clone())).collect();
    made_up_recipes(&mut b, &listed_stacks, &enchantments, &mut out);
    if let Some((_, brews)) = recipes.iter().find(|(k, _)| k == "minecraft:brewing") {
        brewing(&mut b, brews, &mut out);
    }

    // Other mods' categories first, then a tab for every type left.
    let published = api::published();
    let taken: Vec<String> = published.iter().map(|c| c.id.clone()).collect();
    let mut categories: Vec<(CategorySpec, bool)> = published.into_iter().map(|c| (c, true)).collect();
    categories.extend(fallback::categories(host, &custom, &taken));
    categories.push((crate::ores::category(ru, &glue::has_mod), false));
    let mut native_catalysts = Vec::new();
    let natives = native_recipes(&mut b, ru, &categories, &mut out, &mut native_catalysts);

    let catalysts: HashMap<String, u32> = Category::ALL
        .iter()
        .flat_map(|c| c.catalysts().iter())
        .filter_map(|id| b.item(id).map(|i| (id.to_string(), i)))
        .collect();
    let mut index = Index::new(out, |id| catalysts.get(id).copied());
    for (c, ids) in native_catalysts {
        index.add_catalysts(c, ids);
    }
    Data {
        signature,
        ingredients: b.ingredients,
        by_key: b.by_key,
        list,
        index,
        natives,
        tooltips: None,
    }
}

/// One of the game's recipes of a vanilla category.
fn game_recipe(b: &mut Builder<'_>, category: Category, r: &GameRecipe, transmutes: &mut HashSet<String>) -> Option<Recipe> {
    let serializer = r.json.get("type").and_then(Value::as_str).unwrap_or_default().trim_start_matches("minecraft:");
    let base = Recipe { category: Some(category), id: r.id.clone(), book_id: -1, ..Recipe::default() };
    match (category, &r.rule) {
        (Category::Stonecutting, Some(RecipeRule::Stonecutting { input, result })) => Some(Recipe {
            inputs: vec![b.ingredient(input)],
            outputs: vec![vec![b.result(result)]],
            ..base
        }),
        (Category::Smithing, Some(RecipeRule::SmithingTransform { template, base: base_ing, addition, result })) => {
            let base_items = b.ingredient(base_ing);
            let first = base_items.first().map(|s| b.ingredients[s.id as usize].stack.item().id(b.host));
            let output = b.template(result, first.as_deref())?;
            Some(Recipe {
                inputs: vec![
                    template.as_ref().map(|t| b.ingredient(t)).unwrap_or_default(),
                    base_items,
                    addition.as_ref().map(|a| b.ingredient(a)).unwrap_or_default(),
                ],
                outputs: vec![vec![output]],
                ..base
            })
        }
        (Category::Smithing, Some(RecipeRule::SmithingTrim { template, base: base_ing, addition, pattern })) => {
            // The trimmed armour for each base and addition (the addition's
            // `provides_trim_material`), the three slots going together.
            let pattern = match pattern {
                mod_api::RecipeTrimPattern::Reference(id) => id.clone(),
                _ => return None,
            };
            let host = b.host;
            let bases: Vec<String> = base_ing.order.clone();
            let mut additions: Vec<(String, String)> = Vec::new();
            for a in &addition.order {
                let Some(key) = item_id(host, a) else { continue };
                if let Some(mod_api::Tag::String(m)) = host.item_default_component(key, "minecraft:provides_trim_material") {
                    additions.push((a.clone(), m.to_string_lossy()));
                }
            }
            let (mut base_col, mut add_col, mut out_col) = (Vec::new(), Vec::new(), Vec::new());
            for base in &bases {
                for (a, material) in &additions {
                    let key = format!("{base}[minecraft:trim={{material:\"{material}\",pattern:\"{pattern}\"}}]");
                    let (Some(bi), Some(ai), Some(oi)) = (b.item(base), b.item(a), b.key(&key)) else { continue };
                    base_col.push(Stack::one(bi));
                    add_col.push(Stack::one(ai));
                    out_col.push(Stack::one(oi));
                }
            }
            if out_col.is_empty() {
                return None;
            }
            Some(Recipe { inputs: vec![b.ingredient(template), base_col, add_col], outputs: vec![out_col], ..base })
        }
        (Category::Crafting, Some(RecipeRule::Transmute { input, material, min, result, .. })) => {
            // The same transmute twice (a mod repeating vanilla's) shows once.
            if !transmutes.insert(format!("{:?}|{:?}|{}|{:?}", input.order, material.order, min, result.item)) {
                return None;
            }
            let first = input.order.first().cloned();
            let output = b.template(result, first.as_deref())?;
            let mut inputs = vec![b.ingredient(input)];
            for _ in 0..(*min).clamp(1, 8) {
                inputs.push(b.ingredient(material));
            }
            if inputs.iter().any(Vec::is_empty) {
                return None;
            }
            let (inputs, width, height) = jei::crafting_grid(inputs, 0, 0, true);
            Some(Recipe { inputs, outputs: vec![vec![output]], width, height, shapeless: true, ..base })
        }
        (Category::Crafting, None) if serializer == "crafting_shaped" => {
            let pattern: Vec<String> = r.json.get("pattern")?.as_array()?.iter().filter_map(Value::as_str).map(str::to_owned).collect();
            let key = r.json.get("key")?.as_object()?;
            let height = pattern.len() as u32;
            let width = pattern.iter().map(|row| row.chars().count()).max().unwrap_or(0) as u32;
            let mut cells = Vec::new();
            for row in &pattern {
                let mut n = 0;
                for c in row.chars() {
                    cells.push(key.get(&c.to_string()).map(|v| b.ingredient_json(v)).unwrap_or_default());
                    n += 1;
                }
                while n < width {
                    cells.push(Vec::new());
                    n += 1;
                }
            }
            let output = r.results.first()?;
            let (inputs, width, height) = jei::crafting_grid(cells, width, height, false);
            Some(Recipe { inputs, outputs: vec![vec![b.result(output)]], width, height, ..base })
        }
        (Category::Crafting, None) if serializer == "crafting_shapeless" => {
            let cells: Vec<Vec<Stack>> = r.ingredients.iter().map(|i| b.ingredient(i)).collect();
            let output = r.results.first()?;
            let (inputs, width, height) = jei::crafting_grid(cells, 0, 0, true);
            Some(Recipe { inputs, outputs: vec![vec![b.result(output)]], width, height, shapeless: true, ..base })
        }
        (Category::Smelting | Category::Blasting | Category::Smoking | Category::Campfire, None) => {
            let input = r.ingredients.first()?;
            let output = r.results.first()?;
            Some(Recipe {
                inputs: vec![b.ingredient(input)],
                outputs: vec![vec![b.result(output)]],
                ticks: r.cooking_time.unwrap_or(200),
                experience: r.experience.unwrap_or(0.0),
                ..base
            })
        }
        _ => None,
    }
    .filter(|r| r.inputs.iter().any(|s| !s.is_empty()) && r.outputs.iter().any(|o| !o.is_empty()))
}

/// Vanilla's potions in the creative inventory's order (`Potions` registration).
fn vanilla_potion_order(id: &str) -> usize {
    const ORDER: [&str; 46] = [
        "water", "mundane", "thick", "awkward", "night_vision", "long_night_vision", "invisibility", "long_invisibility",
        "leaping", "long_leaping", "strong_leaping", "fire_resistance", "long_fire_resistance", "swiftness",
        "long_swiftness", "strong_swiftness", "slowness", "long_slowness", "strong_slowness", "turtle_master",
        "long_turtle_master", "strong_turtle_master", "water_breathing", "long_water_breathing", "healing",
        "strong_healing", "harming", "strong_harming", "poison", "long_poison", "strong_poison", "regeneration",
        "long_regeneration", "strong_regeneration", "strength", "long_strength", "strong_strength", "weakness",
        "long_weakness", "luck", "slow_falling", "long_slow_falling", "wind_charged", "weaving", "oozing", "infested",
    ];
    id.strip_prefix("minecraft:").and_then(|p| ORDER.iter().position(|o| *o == p)).unwrap_or(ORDER.len())
}

/// Brewing, as the game keeps it (`minecraft:brewing`, `PotionBrewing`'s mixes and
/// a data pack's): a bottle and a reagent make another bottle. Each recipe's
/// `input` is an item with the potions it holds, `reagent` an ingredient and
/// `output` a stack; sorted by the steps from a water bottle, the fewest first.
fn brewing(b: &mut Builder<'_>, recipes: &[GameRecipe], out: &mut Vec<Recipe>) {
    let mut brews: Vec<Recipe> = Vec::new();
    for r in recipes {
        let json = &r.json;
        let Some(input) = json.get("input") else { continue };
        let item = input.get("item").and_then(Value::as_str).unwrap_or_default();
        let potions: Vec<String> = match input.get("potion_contents").and_then(|p| p.get("potions")) {
            Some(Value::String(p)) => vec![p.clone()],
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        let bottles: Vec<Stack> = if potions.is_empty() {
            b.item(item).map(Stack::one).into_iter().collect()
        } else {
            potions
                .iter()
                .filter_map(|p| b.key(&format!("{item}[minecraft:potion_contents={{potion:\"{p}\"}}]")))
                .map(Stack::one)
                .collect()
        };
        let reagent = json.get("reagent").and_then(fallback::names).map(|v| b.ingredient_json(&v)).unwrap_or_default();
        let output = json
            .get("output")
            .and_then(|v| b.host.recipe_result(&v.to_string()).ok().flatten())
            .map(|s| b.result(&s));
        let Some(output) = output else { continue };
        if bottles.is_empty() || reagent.is_empty() {
            continue;
        }
        brews.push(Recipe {
            category: Some(Category::Brewing),
            id: r.id.clone(),
            inputs: vec![bottles, reagent],
            outputs: vec![vec![output]],
            book_id: -1,
            ..Recipe::default()
        });
    }
    // The steps from a water bottle, the fewest first.
    let water = b.key("minecraft:potion[minecraft:potion_contents={potion:\"minecraft:water\"}]");
    let pairs: Vec<(Vec<u32>, u32)> = brews
        .iter()
        .filter_map(|r| Some((r.inputs.first()?.iter().map(|s| s.id).collect(), r.outputs.first()?.first()?.id)))
        .collect();
    let steps = jei::brewing_steps(&pairs, water);
    for r in &mut brews {
        r.steps = r.outputs.first().and_then(|o| o.first()).and_then(|s| steps.get(&s.id)).copied().unwrap_or(u32::MAX);
    }
    brews.sort_by_key(|r| r.steps);
    out.extend(brews);
}

/// Vanilla's enchantments' anvil costs (`Enchantment.anvilCost`, from their data
/// files, which a client can't read): a book's cost is half of it a level.
fn anvil_cost(id: &str) -> u32 {
    match id.trim_start_matches("minecraft:") {
        "protection" | "sharpness" | "efficiency" | "power" | "piercing" | "loyalty" => 1,
        "fire_protection" | "feather_falling" | "projectile_protection" | "smite" | "bane_of_arthropods" | "knockback"
        | "unbreaking" | "quick_charge" | "density" | "lunge" => 2,
        "binding_curse" | "vanishing_curse" | "thorns" | "silk_touch" | "infinity" | "soul_speed" | "swift_sneak" | "channeling" => 8,
        _ => 4,
    }
}

/// The recipes JEI writes itself for vanilla's special crafting (tipped arrows,
/// shield decoration, firework rocket flights), the anvil's enchanted books and
/// the grindstone's disenchanting.
fn made_up_recipes(b: &mut Builder<'_>, listed: &[(u32, ItemStack)], enchantments: &[mod_api::EnchantmentInfo], out: &mut Vec<Recipe>) {
    let host = b.host;
    let made = Recipe { book_id: -1, ..Recipe::default() };
    // Tipped arrows: eight arrows round a lingering potion.
    if let (Some(arrow), true) = (b.item("minecraft:arrow"), item_id(host, "minecraft:tipped_arrow").is_some()) {
        for (id, potion) in listed.iter().filter(|(_, s)| s.item().id(host) == "minecraft:lingering_potion" && !crate::stacks::is_plain(s)) {
            let key = b.ingredients[*id as usize].key.clone();
            let Some(tipped) = b.key(&key.replacen("minecraft:lingering_potion", "minecraft:tipped_arrow", 1)) else { continue };
            let _ = potion;
            let mut inputs = vec![vec![Stack::one(arrow)]; 9];
            inputs[4] = vec![Stack::one(*id)];
            out.push(Recipe {
                category: Some(Category::Crafting),
                id: "minecraft:tipped_arrow".into(),
                inputs,
                outputs: vec![vec![Stack { id: tipped, count: 8, damage: 0 }]],
                width: 3,
                height: 3,
                ..made.clone()
            });
        }
    }
    // Shields with a banner's colour.
    if let Some(shield) = b.item("minecraft:shield") {
        for (id, banner) in listed {
            let item = banner.item().id(host);
            if !item.ends_with("_banner") || !crate::stacks::is_plain(banner) {
                continue;
            }
            let colour = item.trim_start_matches("minecraft:").trim_end_matches("_banner").to_owned();
            let Some(decorated) = b.key(&format!("minecraft:shield[minecraft:base_color=\"{colour}\"]")) else { continue };
            let (inputs, w, h) = jei::crafting_grid(vec![vec![Stack::one(shield)], vec![Stack::one(*id)]], 0, 0, true);
            out.push(Recipe {
                category: Some(Category::Crafting),
                id: "minecraft:shield_decoration".into(),
                inputs,
                outputs: vec![vec![Stack::one(decorated)]],
                width: w,
                height: h,
                shapeless: true,
                ..made.clone()
            });
        }
    }
    // Firework rockets: paper and one to three gunpowder.
    if let (Some(paper), Some(powder)) = (b.item("minecraft:paper"), b.item("minecraft:gunpowder")) {
        for flight in 1..=3 {
            let Some(rocket) = b.key(&format!("minecraft:firework_rocket[minecraft:fireworks={{flight_duration:{flight}b}}]")) else { continue };
            let mut slots = vec![vec![Stack::one(paper)]];
            slots.extend(std::iter::repeat_n(vec![Stack::one(powder)], flight));
            let (inputs, w, h) = jei::crafting_grid(slots, 0, 0, true);
            out.push(Recipe {
                category: Some(Category::Crafting),
                id: "minecraft:firework_rocket".into(),
                inputs,
                outputs: vec![vec![Stack { id: rocket, count: 3, damage: 0 }]],
                width: w,
                height: h,
                shapeless: true,
                ..made.clone()
            });
        }
    }
    // Enchantable items: those that take enchantments, with none yet.
    let enchantable: Vec<(u32, ItemStack)> = listed
        .iter()
        .filter(|(_, s)| {
            let id = s.item().id(host);
            crate::stacks::is_plain(s) && id != "minecraft:book" && id != "minecraft:enchanted_book" && ItemResource::of(s).enchantable(host)
        })
        .cloned()
        .collect();
    // Anvil: each item with each book it takes, every level.
    for (left, stack) in &enchantable {
        let item = stack.item().id(host);
        for e in enchantments {
            if !host.enchantment_supports(&e.id, stack.item()) {
                continue;
            }
            let (mut books, mut outs, mut costs) = (Vec::new(), Vec::new(), Vec::new());
            for level in 1..=e.max_level.max(1) {
                let id = &e.id;
                let (Some(book), Some(result)) = (
                    b.key(&format!("minecraft:enchanted_book[minecraft:stored_enchantments={{\"{id}\":{level}}}]")),
                    b.key(&format!("{item}[minecraft:enchantments={{\"{id}\":{level}}}]")),
                ) else {
                    continue;
                };
                books.push(Stack::one(book));
                outs.push(Stack::one(result));
                costs.push((anvil_cost(id) / 2).max(1) * level);
            }
            if books.is_empty() {
                continue;
            }
            out.push(Recipe {
                category: Some(Category::Anvil),
                inputs: vec![vec![Stack::one(*left)], books],
                outputs: vec![outs],
                cost: costs[0],
                costs,
                ..made.clone()
            });
        }
    }
    // Grindstone: each enchantment and level taken off every item it goes on;
    // the experience back is half the enchantment's least cost, rounded up, to
    // twice that.
    for e in enchantments.iter().filter(|e| !e.curse) {
        for level in 1..=e.max_level.clamp(1, 10) {
            let (mut tops, mut outs) = (Vec::new(), Vec::new());
            for (plain_id, stack) in &enchantable {
                if !host.enchantment_supports(&e.id, stack.item()) {
                    continue;
                }
                let Some(enchanted) = b.key(&format!("{}[minecraft:enchantments={{\"{}\":{level}}}]", stack.item().id(host), e.id)) else { continue };
                tops.push(Stack::one(enchanted));
                outs.push(Stack::one(*plain_id));
            }
            if tops.is_empty() {
                continue;
            }
            let xp = host.enchantment_min_cost(&e.id, level).unwrap_or(0).max(0) as u32;
            out.push(Recipe {
                category: Some(Category::Grindstone),
                inputs: vec![tops, Vec::new()],
                outputs: vec![outs],
                cost: xp.div_ceil(2),
                render_only_output: true,
                ..made.clone()
            });
        }
    }
}

/// The recipes JEI makes up from the game's tables: fuels, composting, the
/// anvil's and the grindstone's repairs, and the furnaces' "any fuel" slot.
fn extra_recipes(b: &mut Builder<'_>, list: &[u32], out: &mut Vec<Recipe>) {
    let host = b.host;
    let listed: Vec<(u32, ItemStack)> = list.iter().map(|&id| (id, b.ingredients[id as usize].stack.clone())).collect();
    let made = Recipe { book_id: -1, ..Recipe::default() };
    // Fuels, the shortest burn first: a furnace smelts an item in 200 ticks; a
    // smoker and a blast furnace burn their fuel twice as fast for items twice
    // as fast.
    let mut fuels: Vec<(u32, u32)> = listed
        .iter()
        .filter(|(_, s)| crate::stacks::is_plain(s))
        .filter_map(|(id, s)| host.item_burn_time(s.item()).filter(|t| *t > 0).map(|t| (t as u32, *id)))
        .collect();
    fuels.sort_by_key(|f| f.0);
    let any_fuel: Vec<Stack> = fuels.iter().map(|&(_, id)| Stack::one(id)).collect();
    for (category, div, item_ticks) in [(Category::SmeltingFuel, 1, 200), (Category::SmokingFuel, 2, 100), (Category::BlastingFuel, 2, 100)] {
        for &(ticks, id) in &fuels {
            out.push(Recipe { category: Some(category), inputs: vec![vec![Stack::one(id)]], ticks: (ticks / div).max(1), item_ticks, ..made.clone() });
        }
    }
    for r in out.iter_mut() {
        if matches!(r.category, Some(Category::Smelting | Category::Smoking | Category::Blasting)) {
            r.fuel = any_fuel.clone();
        }
    }
    // Compostables, the least likely first.
    let mut compost: Vec<(f32, u32)> = listed
        .iter()
        .filter(|(_, s)| crate::stacks::is_plain(s))
        .filter_map(|(id, s)| host.item_compost_chance(s.item()).filter(|c| *c > 0.0).map(|c| (c, *id)))
        .collect();
    compost.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (chance, id) in compost {
        out.push(Recipe { category: Some(Category::Compostable), inputs: vec![vec![Stack::one(id)]], chance, ..made.clone() });
    }
    // Anvil: two worn ones joined (a quarter left each, 12% bonus), and a
    // broken one mended by a quarter with its material; the grindstone joins
    // two worn ones with a 5% bonus, its result only drawn.
    let materials: Vec<(u32, ItemResource)> = listed
        .iter()
        .filter(|(_, s)| crate::stacks::is_plain(s) && host.max_damage(s.item()).unwrap_or(0) == 0)
        .map(|(id, s)| (*id, ItemResource::of(s)))
        .collect();
    let mut grind = Vec::new();
    for (id, stack) in &listed {
        let max = host.max_damage(stack.item()).unwrap_or(0);
        if max == 0 || !crate::stacks::is_plain(stack) {
            continue;
        }
        let worn = |damage: u32| Stack { id: *id, count: 1, damage };
        let quarter = max * 3 / 4;
        out.push(Recipe {
            category: Some(Category::Anvil),
            inputs: vec![vec![worn(quarter)], vec![worn(quarter)]],
            outputs: vec![vec![worn(jei::combined_damage(max, quarter, quarter, 12))]],
            cost: 2,
            ..made.clone()
        });
        let resource = ItemResource::of(stack);
        let repair: Vec<Stack> = materials.iter().filter(|(_, m)| resource.repairable(host, m)).map(|(m, _)| Stack::one(*m)).collect();
        if !repair.is_empty() {
            out.push(Recipe {
                category: Some(Category::Anvil),
                inputs: vec![vec![worn(max)], repair],
                outputs: vec![vec![worn(max - max / 4)]],
                cost: 1,
                ..made.clone()
            });
        }
        grind.push(Recipe {
            category: Some(Category::Grindstone),
            inputs: vec![vec![worn(quarter)], vec![worn(quarter)]],
            outputs: vec![vec![worn(jei::combined_damage(max, quarter, quarter, 5))]],
            render_only_output: true,
            ..made.clone()
        });
    }
    out.extend(grind);
}

/// The categories other mods hand over and the ones read from recipe types no
/// mod describes, into `out`, their catalysts into `catalysts`; what the screen
/// draws of each is returned. Each comes with whether its icon is a station.
fn native_recipes(
    b: &mut Builder<'_>,
    ru: bool,
    categories: &[(CategorySpec, bool)],
    out: &mut Vec<Recipe>,
    catalysts: &mut Vec<(Category, Vec<u32>)>,
) -> Vec<NativeInfo> {
    let mut infos: Vec<NativeInfo> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for (c, icon_is_station) in categories {
        // One category per id: the first mod to hand it over keeps it.
        if c.id.is_empty() || seen.contains(&c.id.as_str()) || infos.len() >= usize::from(u16::MAX) {
            continue;
        }
        seen.push(&c.id);
        let category = Category::Native(infos.len() as u16);
        let (mut width, mut height) = (0.0f32, 0.0f32);
        for r in &c.recipes {
            let inputs: Vec<Vec<Stack>> = r.inputs.iter().map(|alts| alts.iter().flat_map(|s| b.spec(s)).collect()).collect();
            let mut outputs = Vec::new();
            let mut chances = Vec::new();
            let mut output_lines = Vec::new();
            for o in &r.outputs {
                let count = if o.max > 0 { o.min.max(1) } else { o.stack.count };
                let Some(s) = b.spec(&StackSpec::new(o.stack.key.clone(), count)).into_iter().next() else { continue };
                outputs.push(vec![s]);
                let chance = if o.chance.is_finite() { o.chance.clamp(0.0, 1.0) } else { 1.0 };
                chances.push(chance);
                let mut lines: Vec<String> = Vec::new();
                lines.extend(jei::chance_line(ru, chance));
                lines.extend(jei::count_range_line(ru, o.min.max(1), o.max));
                lines.extend(o.notes.iter().cloned());
                output_lines.push(lines);
            }
            // A recipe whose every item is unknown here shows nothing.
            if inputs.iter().all(Vec::is_empty) && outputs.is_empty() {
                continue;
            }
            let has_chances = chances.iter().any(|&c| c < 1.0);
            let pattern_width = r.width;
            let layout = if pattern_width > 0 {
                jei::NativeLayout::of_cols(inputs.len(), outputs.len(), has_chances, pattern_width as usize)
            } else {
                jei::NativeLayout::of(inputs.len(), outputs.len(), has_chances)
            };
            let widest = r
                .notes
                .iter()
                .map(|l| b.host.text_width(&mod_api::Text::literal(l.clone())).unwrap_or(0) as f32)
                .fold(0.0f32, f32::max);
            let (w, h) = layout.size(outputs.len(), r.notes.len(), widest.min(MAX_NATIVE_WIDTH));
            let (w, h) = if r.chart.is_some() { (w.max(CHART_WIDTH), h + CHART_HEIGHT) } else { (w, h) };
            width = width.max(w);
            height = height.max(h);
            out.push(Recipe {
                category: Some(category),
                id: r.id.clone(),
                inputs,
                outputs,
                chances,
                output_lines,
                lines: r.notes.clone(),
                decorations: r.decorations.clone(),
                chart: r.chart.clone(),
                width: pattern_width,
                book_id: -1,
                ..Recipe::default()
            });
        }
        let icon = c.icon.as_ref().and_then(|s| b.spec(s).first().map(|s| s.id));
        let mut ids: Vec<u32> = Vec::new();
        let station = icon_is_station.then_some(c.icon.as_ref()).flatten();
        for s in station.into_iter().chain(c.catalysts.iter()) {
            for st in b.spec(s) {
                if !ids.contains(&st.id) {
                    ids.push(st.id);
                }
            }
        }
        catalysts.push((category, ids));
        if let Some(layout) = &c.layout {
            [width, height] = layout.size.map(f32::from);
        }
        infos.push(NativeInfo {
            layout: c.layout.clone(),
            id: c.id.clone(),
            title: if c.title.is_empty() { c.id.clone() } else { c.title.clone() },
            subtitle: c.subtitle.clone(),
            width: width.max(18.0),
            height: height.max(18.0),
            icon,
        });
    }
    infos
}
