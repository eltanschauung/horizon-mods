// Just Enough Items for Horizon: every recipe type no mod describes. The game
// gives every recipe of a type outside `minecraft` (a content mod's, a data
// pack's) with its JSON (`recipes_of_type`); a type that no mod hands JEI a
// category for (`recipe_categories`) gets a tab of its own here, read
// from the JSON: ingredients (a crafting pattern too), an arrow, results with
// their chances and amounts, fluids, time, experience and energy. Whatever a
// recipe writes that can't be read is left out or named in a line, never the
// recipe: one with anything readable shows, and nothing in it can fail.
// The same rules in JEI, REI and EMI for Horizon.
use crate::api::{CategorySpec, OutputSpec, RecipeSpec, StackSpec};
use crate::runtime as jei;
use mod_api::serde_json::{self, Map, Value};
use mod_api::{ClientHost, Identifier, Recipe};
use std::collections::HashMap;

/// At most this many input slots, output slots and lines a recipe shows.
const MAX_INPUTS: usize = 27;
const MAX_OUTPUTS: usize = 9;
const MAX_NOTES: usize = 8;

fn stack(item: &str, count: u32) -> StackSpec {
    StackSpec::new(item, count)
}

/// A number, also written as a string (`"200"`).
fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Whether the game has item `id`.
pub fn has_item(host: &dyn ClientHost, id: &str) -> bool {
    Identifier::parse(id).ok().and_then(|i| host.item_key(&i)).is_some()
}

/// The items an ingredient's names give (an id, a `#tag` or a list), in order.
pub fn ingredient_items(host: &dyn ClientHost, names: &Value) -> Vec<String> {
    host.recipe_ingredient(&names.to_string()).ok().flatten().map(|i| i.order).unwrap_or_default()
}

/// The `/give` key and count of a stack the game reads from result JSON.
fn result_stack(host: &dyn ClientHost, json: &Value) -> Option<StackSpec> {
    let made = host.recipe_result(&json.to_string()).ok().flatten()?;
    Some(StackSpec::new(crate::stacks::key_of(host, &made), made.count()))
}

/// A recipe inside a wrapper (Forge's `conditional`, `{"recipe": {..}}`), with its own type.
fn unwrap<'a>(json: &'a Value, kind: &'a str) -> (&'a str, &'a Value) {
    let (mut kind, mut json) = (kind, json);
    for _ in 0..4 {
        let inner = json
            .get("recipe")
            .or_else(|| json.get("recipes").and_then(Value::as_array).and_then(|a| a.first()).map(|e| e.get("recipe").unwrap_or(e)));
        match inner.and_then(|i| i.get("type").and_then(Value::as_str).map(|t| (t, i))) {
            Some((t, i)) => {
                kind = t;
                json = i;
            }
            None => break,
        }
    }
    (kind, json)
}

/// A category for each custom recipe type not in `taken` (the ids of the
/// categories mods pushed), by type id; with it, whether its icon is a station
/// found by the type's id (else it is the first recipe's result, not a station),
/// and each recipe's pattern width when it is wider than three (else 0).
pub fn categories(host: &dyn ClientHost, custom: &[(String, std::sync::Arc<[Recipe]>)], taken: &[String]) -> Vec<(CategorySpec, bool)> {
    // The recipes by type, wrapped ones under their own.
    let mut by_type: HashMap<String, Vec<&Value>> = HashMap::new();
    for (kind, list) in custom {
        for r in list.iter() {
            let (kind, json) = unwrap(&r.json, kind);
            let kind = if kind.contains(':') { kind.to_owned() } else { format!("minecraft:{kind}") };
            by_type.entry(kind).or_default().push(json);
        }
    }
    let mut types: Vec<&String> = by_type.keys().filter(|t| !taken.contains(t)).collect();
    types.sort();
    let ru = crate::glue::russian(host);
    let mut out = Vec::new();
    for t in types {
        // A recipe the tables hold twice (the same file from two places) shows once.
        let mut seen = std::collections::HashSet::new();
        let recipes: Vec<RecipeSpec> = by_type[t]
            .iter()
            .filter(|json| seen.insert(json.to_string()))
            .filter_map(|json| recipe(host, ru, json))
            .collect();
        if recipes.is_empty() {
            continue;
        }
        let station = jei::station_candidates(t).into_iter().find(|id| has_item(host, id));
        let icon = match &station {
            Some(s) => Some(stack(s, 1)),
            None => recipes
                .iter()
                .find_map(|r| r.outputs.first().map(|o| o.stack.clone()).or_else(|| r.inputs.iter().flatten().next().cloned())),
        };
        out.push((
            CategorySpec {
                layout: None,
                id: t.clone(),
                title: title(host, t),
                subtitle: String::new(),
                icon,
                catalysts: station.iter().map(|s| stack(s, 1)).collect(),
                recipes,
            },
            station.is_some(),
        ));
    }
    out
}

/// The tab's name: the first lang key that exists, else the type's path in words.
fn title(host: &dyn ClientHost, id: &str) -> String {
    const NONE: &str = "\u{0}";
    for key in jei::type_title_keys(id) {
        if let Some(t) = host.translate(&key).filter(|t| !t.is_empty() && t != NONE) {
            return t;
        }
    }
    jei::pretty_type(id)
}

/// What one recipe's JSON gives: its slots, results and lines.
#[derive(Default)]
struct Read {
    /// A crafting pattern's width when it is wider than three.
    width: u32,
    inputs: Vec<Vec<StackSpec>>,
    outputs: Vec<OutputSpec>,
    notes: Vec<String>,
}

/// The keys inputs come under, first in this order; then any other key that
/// holds no number, flag, result, fluid or what the recipe is about.
const INPUT_KEYS: [&str; 13] = [
    "ingredients", "inputs", "ingredient", "input", "base", "template", "addition", "reagent", "tool", "container", "sidedishes", "side", "mold",
];
/// Keys that say what the recipe is, not what it takes.
const META_KEYS: [&str; 18] = [
    "type", "group", "category", "conditions", "neoforge:conditions", "forge:conditions", "fabric:load_conditions", "show_notification",
    "pattern", "key", "recipe", "recipes", "id", "name", "sound", "subtype", "mode", "comment",
];
const TIME_KEYS: [&str; 8] = ["cookingtime", "cooking_time", "cookingTime", "processing_time", "processingTime", "time", "duration", "ticks"];
const XP_KEYS: [&str; 2] = ["experience", "xp"];
const ENERGY_KEYS: [&str; 4] = ["energy", "energy_cost", "energyCost", "energy_required"];

fn is_output_key(k: &str) -> bool {
    let k = k.to_lowercase();
    ["result", "output", "product", "secondar", "byproduct", "yield", "drops"].iter().any(|w| k.contains(w))
}
fn is_fluid_key(k: &str) -> bool {
    let k = k.to_lowercase();
    k.contains("fluid") || k.contains("liquid")
}

/// One recipe from its JSON; none when nothing in it can be read.
fn recipe(host: &dyn ClientHost, ru: bool, json: &Value) -> Option<RecipeSpec> {
    let obj = json.as_object()?;
    let mut r = Read::default();
    inputs(host, obj, &mut r);
    // Results: the usual keys first, then any other that names one.
    let mut out_keys: Vec<&str> = ["result", "results", "output", "outputs"].into_iter().filter(|k| obj.contains_key(*k)).collect();
    let mut more: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|k| !out_keys.contains(k) && is_output_key(k) && !is_fluid_key(k))
        .collect();
    more.sort();
    out_keys.extend(more);
    for k in out_keys {
        match &obj[k] {
            Value::Array(a) => a.iter().for_each(|v| output(host, v, &mut r)),
            v => output(host, v, &mut r),
        }
    }
    // Fluids under keys of their own (`fluid`, `fluid_input`, `liquid_output`...).
    let mut fluid_keys: Vec<&str> = obj.keys().map(String::as_str).filter(|k| is_fluid_key(k) && !META_KEYS.contains(k)).collect();
    fluid_keys.sort();
    let top_amount = obj.get("amount").and_then(num).map(|a| a.max(0.0) as u64);
    for k in fluid_keys {
        let is_out = is_output_key(k);
        let list: Vec<&Value> = match &obj[k] {
            Value::Array(a) => a.iter().collect(),
            v => vec![v],
        };
        for v in list {
            if let Some((fluid, amount)) = fluid_named(v, top_amount) {
                add_fluid(host, &mut r, !is_out, &fluid, amount, true);
            }
        }
    }
    notes(ru, obj, &mut r.notes);
    // Caps: the rest counted in a line.
    if r.inputs.len() > MAX_INPUTS {
        let n = r.inputs.len() - MAX_INPUTS;
        r.inputs.truncate(MAX_INPUTS);
        r.notes.push(more_line(ru, n, Some(true)));
    }
    if r.outputs.len() > MAX_OUTPUTS {
        let n = r.outputs.len() - MAX_OUTPUTS;
        r.outputs.truncate(MAX_OUTPUTS);
        r.notes.push(more_line(ru, n, Some(false)));
    }
    if r.notes.len() > MAX_NOTES {
        let n = r.notes.len() - (MAX_NOTES - 1);
        r.notes.truncate(MAX_NOTES - 1);
        r.notes.push(more_line(ru, n, None));
    }
    if r.inputs.iter().all(Vec::is_empty) && r.outputs.is_empty() && r.notes.is_empty() {
        return None;
    }
    let id = json.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
    Some(RecipeSpec { id, inputs: r.inputs, width: r.width, outputs: r.outputs, notes: r.notes, decorations: Vec::new(), chart: None })
}

/// The line for what didn't fit: inputs, results or lines.
fn more_line(ru: bool, n: usize, inputs: Option<bool>) -> String {
    match (ru, inputs) {
        (false, Some(true)) => format!("+{n} more inputs"),
        (false, Some(false)) => format!("+{n} more results"),
        (false, None) => format!("+{n} more"),
        (true, Some(true)) => format!("+ ещё входов: {n}"),
        (true, Some(false)) => format!("+ ещё результатов: {n}"),
        (true, None) => format!("+ ещё {n}"),
    }
}

/// The input slots: `key` + `pattern` row by row (three to a row when it is
/// that narrow, spaces empty), then the input keys.
fn inputs(host: &dyn ClientHost, obj: &Map<String, Value>, r: &mut Read) {
    if let (Some(key), Some(pattern)) = (obj.get("key").and_then(Value::as_object), obj.get("pattern").and_then(Value::as_array)) {
        let rows: Vec<&str> = pattern.iter().filter_map(Value::as_str).collect();
        let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0);
        let cols = width.max(jei::NATIVE_INPUT_COLUMNS);
        if cols > jei::NATIVE_INPUT_COLUMNS {
            r.width = cols as u32;
        }
        for row in rows {
            let mut n = 0;
            for c in row.chars() {
                let cell = key.get(&c.to_string()).and_then(|v| slot(host, v, r, true));
                r.inputs.push(cell.unwrap_or_default());
                n += 1;
            }
            while n < cols {
                r.inputs.push(Vec::new());
                n += 1;
            }
        }
        // The last row's padding draws nothing.
        while r.inputs.last().is_some_and(Vec::is_empty) {
            r.inputs.pop();
        }
    }
    let mut keys: Vec<(&str, bool)> = INPUT_KEYS.iter().filter(|k| obj.contains_key(**k)).map(|k| (*k, true)).collect();
    let mut more: Vec<&str> = obj
        .iter()
        .filter(|(k, v)| {
            let k = k.as_str();
            !INPUT_KEYS.contains(&k)
                && !META_KEYS.contains(&k)
                && !TIME_KEYS.contains(&k)
                && !XP_KEYS.contains(&k)
                && !ENERGY_KEYS.contains(&k)
                && !["count", "amount", "chance", "probability", "width", "height"].contains(&k)
                && !is_output_key(k)
                && !is_fluid_key(k)
                && matches!(v, Value::String(_) | Value::Array(_) | Value::Object(_))
        })
        .map(|(k, _)| k.as_str())
        .collect();
    more.sort();
    // A known input key names its unreadable items in a line; another key only when it looks like an id.
    keys.extend(more.into_iter().map(|k| (k, false)));
    for (name, known) in keys {
        match &obj[name] {
            // Under a plural key a list is the slots; under a singular one, one
            // slot's alternatives (as vanilla reads `"ingredient": [..]`).
            Value::Array(a) if name.ends_with('s') => {
                for v in a {
                    if let Some(s) = slot(host, v, r, known) {
                        r.inputs.push(s);
                    }
                }
            }
            v => {
                if let Some(s) = slot(host, v, r, known) {
                    r.inputs.push(s);
                }
            }
        }
    }
}

/// One slot: an ingredient as the game reads it, with its count; an exact
/// stack with its components; a fluid as its bucket (and a line). What can't
/// be read is named in a line (`loud`: always; else only an id-like name).
fn slot(host: &dyn ClientHost, v: &Value, r: &mut Read, loud: bool) -> Option<Vec<StackSpec>> {
    if let Some((fluid, amount)) = fluid_of(host, v) {
        add_fluid(host, r, true, &fluid, amount, false);
        return bucket(host, &fluid).map(|b| vec![b]);
    }
    let (count, _) = count_of(v);
    // `{"item"|"id": .., "components": {..}}`: that exact stack.
    if let Some(o) = v.as_object()
        && o.get("components").is_some_and(Value::is_object)
        && let Some(id) = o.get("item").or_else(|| o.get("id")).and_then(Value::as_str)
    {
        let json = serde_json::json!({ "id": id, "count": 1, "components": o["components"] });
        if let Some(made) = result_stack(host, &json) {
            return Some(vec![StackSpec::new(made.key, count)]);
        }
    }
    let names = names(v)?;
    let items: Vec<StackSpec> = ingredient_items(host, &names).iter().map(|i| stack(i, count)).collect();
    if !items.is_empty() {
        return Some(items);
    }
    // Items this game doesn't have: a fluid's bucket when it has an amount, else a line.
    let first = match &names {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => a.iter().find_map(Value::as_str).map(str::to_owned),
        _ => None,
    };
    let first = first?;
    let amount = v.get("amount").and_then(num).unwrap_or(0.0);
    if amount >= 10.0
        && let Some(b) = bucket(host, &first)
    {
        add_fluid(host, r, true, &first, amount as u64, false);
        return Some(vec![b]);
    }
    if loud || first.contains(':') || first.starts_with('#') {
        r.notes.push(if count > 1 { format!("{first} ×{count}") } else { first });
    }
    None
}

/// An ingredient's items and tags as the game's reader takes them (a name or
/// a list of names), from the shapes mods write: `"id"`, `"#tag"`, a list,
/// `{"item": ..}`, `{"tag": ..}`, `{"items": [..]}`, `{"ingredient": .., "count": n}`,
/// NeoForge's compound (`children`, `values`) and difference (`base`).
pub fn names(v: &Value) -> Option<Value> {
    match v {
        Value::String(s) if !s.is_empty() => Some(v.clone()),
        Value::Array(a) => {
            let mut out = Vec::new();
            for e in a {
                match names(e) {
                    Some(Value::Array(inner)) => out.extend(inner),
                    Some(one) => out.push(one),
                    None => {}
                }
            }
            (!out.is_empty()).then_some(Value::Array(out))
        }
        Value::Object(o) => {
            if let Some(tag) = o.get("tag").and_then(Value::as_str) {
                return Some(Value::String(format!("#{}", tag.trim_start_matches('#'))));
            }
            for k in ["item", "id", "items", "ingredient", "value", "values", "children", "base", "stack"] {
                if let Some(found) = o.get(k).and_then(names) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// A `count` (or `amount`): a number (also as a string), or `{min, max}`.
fn count_of(v: &Value) -> (u32, u32) {
    let clamp = |n: f64| n.clamp(1.0, 9999.0) as u32;
    match v.get("count").or_else(|| v.get("amount")) {
        Some(Value::Object(o)) => {
            let min = clamp(o.get("min").and_then(num).unwrap_or(1.0));
            let max = clamp(o.get("max").and_then(num).unwrap_or(f64::from(min))).max(min);
            (min, max)
        }
        Some(n) => {
            let n = clamp(num(n).unwrap_or(1.0));
            (n, n)
        }
        None => (1, 1),
    }
}

/// A fluid an input or result names (`{"fluid": "minecraft:water", "amount": 1000}`,
/// a FluidStack `{"id": "minecraft:lava", "amount": 250}` whose id is no item,
/// or `{"fluid": {"id": ..}}`), with its amount in mB.
fn fluid_of(host: &dyn ClientHost, v: &Value) -> Option<(String, u64)> {
    let o = v.as_object()?;
    let amount = |o: &Map<String, Value>| o.get("amount").and_then(num).map_or(1000, |a| a.max(0.0) as u64);
    match o.get("fluid").or_else(|| o.get("liquid")) {
        Some(Value::String(f)) => Some((f.clone(), amount(o))),
        Some(Value::Object(inner)) => {
            let id = inner.get("id").or_else(|| inner.get("fluid")).or_else(|| inner.get("FluidName")).and_then(Value::as_str)?;
            Some((id.to_owned(), inner.get("amount").and_then(num).map_or_else(|| amount(o), |a| a.max(0.0) as u64)))
        }
        _ => {
            let id = o.get("id").and_then(Value::as_str)?;
            (o.contains_key("amount") && !o.contains_key("count") && !has_item(host, id)).then(|| (id.to_owned(), amount(o)))
        }
    }
}

/// A fluid under a fluid key: a name (the recipe's `amount`, else 1000 mB) or a fluid stack.
fn fluid_named(v: &Value, top_amount: Option<u64>) -> Option<(String, u64)> {
    match v {
        Value::String(s) if !s.is_empty() => Some((s.clone(), top_amount.unwrap_or(1000))),
        Value::Object(o) => {
            let id = o
                .get("fluid")
                .or_else(|| o.get("id"))
                .or_else(|| o.get("FluidName"))
                .or_else(|| o.get("tag"))
                .and_then(|f| f.as_str().or_else(|| f.get("id").and_then(Value::as_str)))?;
            let amount = o.get("amount").and_then(num).map(|a| a.max(0.0) as u64).or(top_amount).unwrap_or(1000);
            Some((id.to_owned(), amount))
        }
        _ => None,
    }
}

/// A fluid's bucket, when the game has one (`minecraft:water` -> `minecraft:water_bucket`).
fn bucket(host: &dyn ClientHost, fluid: &str) -> Option<StackSpec> {
    let (ns, path) = fluid.trim_start_matches('#').split_once(':').unwrap_or(("minecraft", fluid));
    let id = format!("{ns}:{path}_bucket");
    has_item(host, &id).then(|| stack(&id, 1))
}

/// A fluid's line (`Water: 1000 mB`, a result's `→ Lava: 1000 mB`), and its
/// bucket as a result, or as an input slot when `slot` (a fluid key's).
fn add_fluid(host: &dyn ClientHost, r: &mut Read, input: bool, fluid: &str, amount: u64, slot: bool) {
    let clean = fluid.trim_start_matches('#');
    let (ns, path) = clean.split_once(':').unwrap_or(("minecraft", clean));
    let name = host.translate(&format!("block.{ns}.{path}")).unwrap_or_else(|| jei::pretty_type(clean));
    r.notes.push(if input { format!("{name}: {amount} mB") } else { format!("→ {name}: {amount} mB") });
    if let Some(b) = bucket(host, fluid) {
        if !input {
            r.outputs.push(OutputSpec { stack: b, chance: 1.0, min: 1, max: 1, notes: Vec::new() });
        } else if slot {
            r.inputs.push(vec![b]);
        }
    }
}

/// One result: an id, a stack (its components kept), a tag (its first item),
/// or a wrapper with its chance (`{"item"|"result"|"stack"|"output": ..,
/// "chance"|"probability": p}`, p from 0 to 1 or as a percent).
fn output(host: &dyn ClientHost, v: &Value, r: &mut Read) {
    if let Some((fluid, amount)) = fluid_of(host, v) {
        add_fluid(host, r, false, &fluid, amount, false);
        return;
    }
    let chance = v.get("chance").or_else(|| v.get("probability")).and_then(num).map_or(1.0, |c| {
        let c = if c > 1.0 { c / 100.0 } else { c };
        c.clamp(0.0, 1.0) as f32
    });
    // The stack inside a wrapper, when the wrapper itself names none.
    let inner = if v.get("id").is_none() && v.get("tag").is_none() {
        ["item", "result", "stack", "output"].iter().find_map(|k| v.get(*k).filter(|i| i.is_object())).unwrap_or(v)
    } else {
        v
    };
    let counts = if inner.get("count").is_some() || inner.get("amount").is_some() { count_of(inner) } else { count_of(v) };
    let (min, max) = counts;
    let (id, base) = match inner {
        Value::String(s) if !s.is_empty() => (s.clone(), Map::new()),
        Value::Object(o) => {
            if let Some(tag) = o.get("tag").and_then(Value::as_str) {
                // A tag: its first item.
                let first = ingredient_items(host, &Value::String(format!("#{}", tag.trim_start_matches('#')))).first().cloned();
                match first {
                    Some(item) => (item, Map::new()),
                    None => {
                        r.notes.push(format!("→ #{}", tag.trim_start_matches('#')));
                        return;
                    }
                }
            } else {
                let Some(id) = o.get("id").or_else(|| o.get("item")).or_else(|| o.get("name")).and_then(Value::as_str) else {
                    return;
                };
                (id.to_owned(), o.clone())
            }
        }
        _ => return,
    };
    // Its components ride along when the game can read them.
    let mut full = base;
    full.remove("item");
    full.remove("name");
    full.remove("chance");
    full.remove("probability");
    full.insert("id".into(), Value::String(id.clone()));
    full.insert("count".into(), Value::from(min.min(99)));
    let made = result_stack(host, &Value::Object(full))
        .or_else(|| result_stack(host, &serde_json::json!({ "id": id, "count": min.min(99) })));
    let Some(made) = made else {
        // An item this game doesn't have: named in a line.
        r.notes.push(if min > 1 { format!("→ {id} ×{min}") } else { format!("→ {id}") });
        return;
    };
    r.outputs.push(OutputSpec {
        stack: StackSpec::new(made.key, min),
        chance,
        min,
        max,
        notes: Vec::new(),
    });
}

/// Its time (`cookingtime`, `time`, `duration`... in ticks), experience and energy.
fn notes(ru: bool, obj: &Map<String, Value>, notes: &mut Vec<String>) {
    if let Some(t) = TIME_KEYS.iter().find_map(|k| obj.get(*k).and_then(num)).filter(|t| *t > 0.0) {
        notes.push(jei::ticks_note(ru, t));
    }
    if let Some(xp) = XP_KEYS.iter().find_map(|k| obj.get(*k).and_then(num)).filter(|x| *x > 0.0) {
        notes.push(jei::experience(ru, xp as f32));
    }
    if let Some(fe) = ENERGY_KEYS.iter().find_map(|k| obj.get(*k).and_then(num)).filter(|e| *e > 0.0) {
        notes.push(format!("{} FE", fe.round() as i64));
    }
}
