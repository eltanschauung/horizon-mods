// Just Enough Items for Horizon: what other mods hand JEI, through the two public
// functions of the crate root (`recipe_categories`, `show_recipes`), which a mod
// calls under an optional `[dependencies]` entry and `mod_api::if_installed!`.
// The categories come as JSON in one schema, "horizon recipe categories v1",
// that REI and EMI for Horizon read too, so a mod writes it once and hands the
// same value to every viewer installed. The schema:
//
// { "categories": [ {
//     "id": "mymod:crusher",            the recipe type it lays out (a type no mod
//                                       describes gets a tab read from its JSON instead)
//     "title": "Crusher", "subtitle": "",    in the game's language
//     "icon": "mymod:crusher",          a stack: "/give" syntax, or {"item": .., "count": n}
//     "catalysts": ["mymod:crusher"],   the stations; "uses" of one shows every recipe
//     "recipes": [ {
//       "id": "mymod:crushing/iron",    optional
//       "inputs": [["minecraft:iron_ore"], ["#minecraft:coals"...]], one list of
//                                       alternatives per slot ("#tag" for a tag)
//       "width": 0,                     optional: a crafting pattern's width when over 3
//       "outputs": [ {"item": "minecraft:raw_iron", "count": 2,
//                     "chance": 0.5, "min": 1, "max": 3, "notes": ["…"]} ],
//       "chart": {"from": -64, "values": [0.1, 0.2]},    optional: how much there is of it at
//                                       each height, from the lowest, drawn as bars
//       "notes": ["Energy: 400 FE"] } ] } ] }
//
// Optional category "layout" supplies a GUI atlas "sprite", "size": [w, h],
// and "inputs"/"outputs" arrays of [x, y] slot positions. With a layout,
// each recipe may supply "decorations": [{ "sprite": ..., "position": [x, y],
// "size": [w, h], "tooltip": "..." }]. Slots keep their normal recipe lookups.
// Unknown fields are ignored, and whatever can't be read leaves that part out.
use crate::runtime::Lookup;
use mod_api::serde_json::Value;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A stack a category names: a `/give`-syntax key and its count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StackSpec {
    pub key: String,
    pub count: u32,
}

impl StackSpec {
    pub fn new(key: impl Into<String>, count: u32) -> StackSpec {
        StackSpec { key: key.into(), count: count.max(1) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputSpec {
    pub stack: StackSpec,
    /// 0 to 1.
    pub chance: f32,
    /// A count range when `max` > 0.
    pub min: u32,
    pub max: u32,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecipeSpec {
    pub decorations: Vec<Decoration>,
    pub id: String,
    pub inputs: Vec<Vec<StackSpec>>,
    /// A crafting pattern's width when it is wider than three, else 0.
    pub width: u32,
    pub outputs: Vec<OutputSpec>,
    pub notes: Vec<String>,
    pub chart: Option<Chart>,
}

/// How much there is of something at each height, drawn under a recipe's notes.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// The height of the first value.
    pub from: i32,
    pub values: Vec<f32>,
}

fn parse_chart(v: Option<&Value>) -> Option<Chart> {
    let v = v?;
    let values: Vec<f32> =
        v["values"].as_array()?.iter().take(4096).map(|n| n.as_f64().map_or(0.0, |n| n as f32)).map(|n| if n.is_finite() { n.max(0.0) } else { 0.0 }).collect();
    (!values.is_empty()).then(|| Chart { from: v["from"].as_i64().and_then(|n| i32::try_from(n).ok()).unwrap_or(0), values })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CategorySpec {
    pub layout: Option<Layout>,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: Option<StackSpec>,
    pub catalysts: Vec<StackSpec>,
    pub recipes: Vec<RecipeSpec>,
}

/// A background sprite and the top-left position of each 16 px stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub sprite: String,
    pub size: [u16; 2],
    pub inputs: Vec<[u16; 2]>,
    pub outputs: Vec<[u16; 2]>,
}

/// A recipe-specific sprite with an optional hover tooltip.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoration {
    pub sprite: String,
    pub position: [u16; 2],
    pub size: [u16; 2],
    pub tooltip: String,
}

fn pair(v: &Value) -> Option<[u16; 2]> {
    let [x, y] = v.as_array()?.as_slice() else { return None };
    Some([u16::try_from(x.as_u64()?).ok()?, u16::try_from(y.as_u64()?).ok()?])
}

fn fits(position: [u16; 2], size: [u16; 2], bounds: [u16; 2]) -> bool {
    (0..2).all(|axis| size[axis] > 0 && position[axis].saturating_add(size[axis]) <= bounds[axis])
}

fn parse_layout(v: &Value) -> Option<Layout> {
    let size = pair(&v["size"])?;
    if !size.iter().all(|axis| (16..=220).contains(axis)) {
        return None;
    }
    let slots = |key: &str| -> Option<Vec<[u16; 2]>> {
        v[key].as_array()?.iter().map(|slot| {
            let position = pair(slot)?;
            fits(position, [16, 16], size).then_some(position)
        }).collect()
    };
    Some(Layout { sprite: v["sprite"].as_str()?.to_owned(), size,
        inputs: slots("inputs")?, outputs: slots("outputs")? })
}

fn decorations(recipe: &Value, layout: &Layout) -> Vec<Decoration> {
    recipe["decorations"].as_array().into_iter().flatten().filter_map(|v| {
        let position = pair(&v["position"])?;
        let size = pair(&v["size"])?;
        fits(position, size, layout.size).then_some(Decoration {
            sprite: v["sprite"].as_str()?.to_owned(), position, size,
            tooltip: v["tooltip"].as_str().unwrap_or_default().to_owned(),
        })
    }).collect()
}

/// The categories each mod handed over, in the order they came.
static PUBLISHED: Mutex<Vec<(String, Vec<CategorySpec>)>> = Mutex::new(Vec::new());
/// Moves each time a mod hands categories over: JEI makes its tables again.
static VERSION: AtomicU64 = AtomicU64::new(0);
/// The stack a mod asked JEI to show, waiting for the next frame.
static LOOKUP: Mutex<Option<(String, Lookup)>> = Mutex::new(None);

pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

/// Every mod's categories, in the order the mods handed them over.
pub fn published() -> Vec<CategorySpec> {
    PUBLISHED.lock().map(|v| v.iter().flat_map(|(_, c)| c.iter().cloned()).collect()).unwrap_or_default()
}

pub fn set(mod_id: &str, json: &Value) {
    let categories = parse_categories(json);
    if let Ok(mut v) = PUBLISHED.lock() {
        v.retain(|(id, _)| id != mod_id);
        if !categories.is_empty() {
            v.push((mod_id.to_owned(), categories));
        }
    }
    VERSION.fetch_add(1, Ordering::AcqRel);
}

pub fn ask(key: &str, lookup: Lookup) {
    if let Ok(mut l) = LOOKUP.lock() {
        *l = Some((key.to_owned(), lookup));
    }
}

pub fn take_lookup() -> Option<(String, Lookup)> {
    LOOKUP.lock().ok()?.take()
}

// ---- the schema ----------------------------------------------------------------------

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A stack: `"key"` or `{"item"|"id": key, "count": n}`.
pub fn parse_stack(v: &Value) -> Option<StackSpec> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(StackSpec::new(s.trim(), 1)),
        Value::Object(o) => {
            let key = o.get("item").or_else(|| o.get("id")).and_then(Value::as_str)?.trim();
            let count = number(o.get("count")).map_or(1, |n| n.clamp(1.0, 9999.0) as u32);
            (!key.is_empty()).then(|| StackSpec::new(key, count))
        }
        _ => None,
    }
}

/// A slot: a list of alternatives, or one stack.
fn parse_slot(v: &Value) -> Vec<StackSpec> {
    match v {
        Value::Array(a) => a.iter().filter_map(parse_stack).collect(),
        v => parse_stack(v).into_iter().collect(),
    }
}

fn parse_output(v: &Value) -> Option<OutputSpec> {
    let stack = parse_stack(v)?;
    let o = v.as_object();
    let field = |k: &str| o.and_then(|o| o.get(k));
    let chance = number(field("chance")).map_or(1.0, |c| c.clamp(0.0, 1.0) as f32);
    let min = number(field("min")).map_or(stack.count, |n| n.clamp(1.0, 9999.0) as u32);
    let max = number(field("max")).map_or(0, |n| n.clamp(0.0, 9999.0) as u32);
    let notes = field("notes").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default();
    Some(OutputSpec { stack, chance, min, max, notes })
}

fn parse_recipe(v: &Value) -> Option<RecipeSpec> {
    let o = v.as_object()?;
    let list = |k: &str| o.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    Some(RecipeSpec {
        decorations: Vec::new(),
        chart: parse_chart(o.get("chart")),
        id: text(o.get("id")),
        inputs: list("inputs").iter().map(parse_slot).collect(),
        width: number(o.get("width")).map_or(0, |w| w.clamp(0.0, 9.0) as u32),
        outputs: list("outputs").iter().filter_map(parse_output).collect(),
        notes: list("notes").iter().filter_map(Value::as_str).map(str::to_owned).collect(),
    })
}

fn parse_category(v: &Value) -> Option<CategorySpec> {
    let o = v.as_object()?;
    let id = text(o.get("id"));
    if id.is_empty() {
        return None;
    }
    let recipes = o.get("recipes").and_then(Value::as_array);
    let mut layout = parse_layout(&v["layout"]);
    let mut specs: Vec<_> = recipes.into_iter().flatten().filter_map(parse_recipe).collect();
    if layout.as_ref().is_some_and(|l| specs.iter().any(|r|
        r.inputs.len() > l.inputs.len() || r.outputs.len() > l.outputs.len()
    )) {
        layout = None;
    }
    if let Some(l) = &layout {
        for (spec, value) in specs.iter_mut().zip(recipes.into_iter().flatten().filter(|r| r.is_object())) {
            spec.decorations = decorations(value, l);
        }
    }
    Some(CategorySpec {
        layout,
        title: text(o.get("title")),
        subtitle: text(o.get("subtitle")),
        icon: o.get("icon").and_then(parse_stack),
        catalysts: o.get("catalysts").map(parse_slot).unwrap_or_default(),
        recipes: specs,
        id,
    })
}

/// `{"categories": [..]}`, or the list itself.
pub fn parse_categories(json: &Value) -> Vec<CategorySpec> {
    let list = json.get("categories").unwrap_or(json);
    list.as_array().map(|a| a.iter().filter_map(parse_category).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn categories_read_from_the_schema() {
        let v = json!({ "categories": [ {
            "id": "mymod:crusher", "title": "Crusher", "icon": "mymod:crusher",
            "catalysts": ["mymod:crusher", {"item": "mymod:big_crusher"}],
            "recipes": [ {
                "inputs": [["minecraft:iron_ore", "#minecraft:coals"], {"item": "minecraft:stick", "count": 2}],
                "outputs": [ {"item": "minecraft:raw_iron", "count": 2, "chance": 0.5, "max": 3, "notes": ["x"]}, "minecraft:gravel" ],
                "chart": {"from": -64, "values": [0.5, -1, "x"]},
                "notes": ["Energy: 400 FE"]
            }, "broken" ]
        }, {"title": "no id"} ] });
        let c = parse_categories(&v);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].catalysts.len(), 2);
        let r = &c[0].recipes[0];
        assert_eq!(c[0].recipes.len(), 1);
        assert_eq!(r.inputs[0].len(), 2);
        assert_eq!(r.inputs[1], vec![StackSpec::new("minecraft:stick", 2)]);
        assert_eq!(r.outputs[0].chance, 0.5);
        assert_eq!((r.outputs[0].min, r.outputs[0].max), (2, 3));
        assert_eq!(r.outputs[1].stack.key, "minecraft:gravel");
        assert_eq!(r.chart, Some(Chart { from: -64, values: vec![0.5, 0.0, 0.0] }));
        assert_eq!(r.notes, vec!["Energy: 400 FE".to_owned()]);
    }
}

#[cfg(test)]
mod graphical_layout_tests {
    use super::*;
    use crate::runtime::{Category, Index, Recipe, Stack};

    #[test]
    fn layout_keeps_lookup_slots_and_accepts_only_in_bounds_icons() {
        let categories = parse_categories(&mod_api::serde_json::json!([{
            "id": "test:ritual",
            "catalysts": ["test:shrine"],
            "layout": {
                "sprite": "test:gui/ritual", "size": [184, 184],
                "inputs": [[84, 30]], "outputs": [[84, 84]]
            },
            "recipes": [{
                "inputs": ["test:ingredient"], "outputs": ["test:result"],
                "decorations": [
                    {"sprite": "test:gui/moon", "position": [164, 4], "size": [16, 16], "tooltip": "Full Moon"},
                    {"sprite": "test:gui/moon", "position": [170, 4], "size": [16, 16]}
                ]
            }]
        }]));
        let category = &categories[0];
        assert_eq!(category.layout.as_ref().unwrap().inputs, [[84, 30]]);
        let spec = &category.recipes[0];
        assert_eq!(spec.inputs[0][0].key, "test:ingredient");
        assert_eq!(spec.outputs[0].stack.key, "test:result");
        assert_eq!(spec.decorations.len(), 1);
        assert_eq!(spec.decorations[0].tooltip, "Full Moon");

        let kind = Category::Native(0);
        let mut index = Index::new(vec![Recipe {
            category: Some(kind), inputs: vec![vec![Stack::one(1)]],
            outputs: vec![vec![Stack::one(2)]], decorations: spec.decorations.clone(),
            ..Recipe::default()
        }], |_| None);
        index.add_catalysts(kind, vec![3]);
        for query in [Lookup::Uses(1), Lookup::Recipes(2), Lookup::Uses(3)] {
            assert_eq!(index.lookup(query), vec![(kind, vec![0])]);
        }
    }
}
