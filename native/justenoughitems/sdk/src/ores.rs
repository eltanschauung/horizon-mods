// Just Enough Items for Horizon: the ore generation category. Where each ore generates comes from
// `ores_table`, which `tools/gen_ores.py` makes from the worldgen files of the game and the mods (no
// call of the mod API reads worldgen). One recipe an ore and dimension: the ore and its drops, how
// it generates in words, and a chart of how common it is at each height.
use crate::ores_table::TABLE;
use crate::api::{CategorySpec, Chart, OutputSpec, RecipeSpec, StackSpec};

pub const ID: &str = "justenoughitems:ore_generation";

/// One way an ore generates.
#[derive(Clone, Debug, PartialEq)]
struct Feature {
    /// More of it in the middle of its heights (a trapezoid with no plateau), or the same in all.
    triangle: bool,
    /// One of the terrain's own big veins, which have no tries.
    big: bool,
    low: i32,
    high: i32,
    /// Tries a chunk.
    tries: f64,
    size: u32,
    /// The mod that adds it.
    needs: Option<String>,
    /// The biomes it is only in.
    place: Option<String>,
}

impl Feature {
    fn read(text: &str) -> Option<Feature> {
        let f: Vec<&str> = text.split_whitespace().collect();
        let [shape, low, high, tries, size, needs, place] = f.as_slice() else { return None };
        let given = |s: &str| (s != "-").then(|| s.replace('_', " "));
        Some(Feature {
            triangle: *shape == "t",
            big: *shape == "v",
            low: low.parse().ok()?,
            high: high.parse().ok()?,
            tries: tries.parse().ok()?,
            size: size.parse().ok()?,
            needs: (*needs != "-").then(|| (*needs).to_owned()),
            place: given(place),
        })
    }

    /// The share of its tries that are at height `y`.
    fn share(&self, y: i32) -> f64 {
        if y < self.low || y > self.high {
            return 0.0;
        }
        if !self.triangle {
            return 1.0 / f64::from(self.high - self.low + 1);
        }
        let half = f64::from(self.high - self.low) / 2.0 + 1.0;
        let middle = f64::from(self.high + self.low) / 2.0;
        (1.0 - (f64::from(y) - middle).abs() / half) / half
    }

    /// Its tries a chunk that are inside the world.
    fn inside(&self, world: (i32, i32)) -> f64 {
        self.tries * (world.0..world.1).map(|y| self.share(y)).sum::<f64>()
    }

    fn heights(&self, world: (i32, i32)) -> (i32, i32) {
        (self.low.max(world.0), self.high.min(world.1 - 1))
    }

    /// A vein that is a find, not what the ore is mined from.
    fn rare(&self) -> bool {
        self.big || self.tries < 0.05
    }
}

/// The lowest height of a dimension and the one over its highest.
fn world(dimension: &str) -> (i32, i32) {
    match dimension {
        "nether" => (0, 128),
        "end" => (0, 256),
        _ => (-64, 320),
    }
}

fn dimension_name(ru: bool, dimension: &str) -> &'static str {
    match (dimension, ru) {
        ("nether", false) => "The Nether",
        ("nether", true) => "Незер",
        ("end", false) => "The End",
        ("end", true) => "Энд",
        (_, false) => "Overworld",
        (_, true) => "Верхний мир",
    }
}

/// The heights with more of the ore than those round them, the best first, three at most: the
/// middle of each stretch that is as good all along. None when every height is as good.
fn best(values: &[f32], low: i32) -> Vec<i32> {
    let top = values.iter().copied().fold(0.0f32, f32::max);
    let same = |a: f32, b: f32| (a - b).abs() <= top * 1e-4;
    let mut found: Vec<(f32, i32)> = Vec::new();
    let mut i = 0;
    while i < values.len() {
        let mut j = i;
        while j + 1 < values.len() && same(values[j + 1], values[i]) {
            j += 1;
        }
        let under = |n: Option<usize>| n.and_then(|n| values.get(n)).is_none_or(|v| *v < values[i]);
        if values[i] > top * 0.15 && under(i.checked_sub(1)) && under(Some(j + 1)) && j - i < 32 {
            found.push((values[i], low + ((i + j) / 2) as i32));
        }
        i = j + 1;
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(3);
    found.into_iter().map(|(_, y)| y).collect()
}

fn sizes(features: &[&Feature]) -> String {
    let (low, high) = (features.iter().map(|f| f.size).min().unwrap_or(0), features.iter().map(|f| f.size).max().unwrap_or(0));
    if low == high { low.to_string() } else { format!("{low}-{high}") }
}

fn veins(ru: bool, a_chunk: f64) -> String {
    let n = if a_chunk >= 10.0 { format!("{a_chunk:.0}") } else { format!("{a_chunk:.1}").trim_end_matches(".0").to_owned() };
    match (a_chunk < 0.95, ru) {
        (true, false) => format!("1 vein in {:.0} chunks", 1.0 / a_chunk.max(1e-6)),
        (true, true) => format!("1 жила на {:.0} чанков", 1.0 / a_chunk.max(1e-6)),
        (false, false) => format!("About {n} veins a chunk"),
        (false, true) => format!("Около {n} жил на чанк"),
    }
}

fn recipe(ru: bool, dimension: &str, blocks: &str, drops: &str, features: &[Feature]) -> Option<RecipeSpec> {
    let world = world(dimension);
    // What the chart shows: how the ore generates everywhere, or where it does at all.
    let mut main: Vec<&Feature> = features.iter().filter(|f| !f.rare() && f.place.is_none()).collect();
    if main.is_empty() {
        main = features.iter().filter(|f| !f.rare()).collect();
    }
    if main.is_empty() {
        main = features.iter().collect();
    }
    let first = main.first()?;
    let values: Vec<f32> =
        (world.0..world.1).map(|y| main.iter().map(|f| f.tries * f64::from(f.size) * f.share(y)).sum::<f64>() as f32).collect();
    let low = main.iter().map(|f| f.heights(world).0).min()?;
    let high = main.iter().map(|f| f.heights(world).1).max()?;
    let at = |low: i32, high: i32| if ru { format!("Y от {low} до {high}") } else { format!("Y {low} to {high}") };
    let size = |s: String| if ru { format!("(размер {s})") } else { format!("(size {s})") };
    let mut notes = Vec::new();
    let place = first.place.as_ref().map(|p| format!(", {p}")).unwrap_or_default();
    notes.push(format!("{}{place}: {}", dimension_name(ru, dimension), at(low, high)));
    let best = best(&values, world.0);
    if !best.is_empty() {
        let ys: Vec<String> = best.iter().map(|y| format!("Y {y}")).collect();
        notes.push(format!("{}: {}", if ru { "Больше всего" } else { "Most common" }, ys.join(", ")));
    }
    notes.push(format!("{} {}", veins(ru, main.iter().map(|f| f.inside(world)).sum()), size(sizes(&main))));
    for f in features.iter().filter(|f| !main.contains(f)) {
        let (low, high) = f.heights(world);
        if f.big {
            notes.push(format!("{}: {}", if ru { "Большие рудные жилы" } else { "Large ore veins" }, at(low, high)));
            continue;
        }
        let v = veins(ru, f.inside(world));
        let name = match (&f.place, ru) {
            (Some(p), _) => p.as_str(),
            (None, false) => "Rich veins",
            (None, true) => "Богатые жилы",
        };
        notes.push(format!("{name}: {} {}, {}", v.to_lowercase(), size(f.size.to_string()), at(low, high)));
    }
    let output = |key: &str| OutputSpec { stack: StackSpec::new(key, 1), chance: 1.0, min: 1, max: 0, notes: Vec::new() };
    Some(RecipeSpec {
        outputs: blocks.split_whitespace().chain(drops.split_whitespace()).map(output).collect(),
        notes,
        chart: Some(Chart { from: world.0, values }),
        ..RecipeSpec::default()
    })
}

/// The category, with what the mods `installed` says are here add.
pub fn category(ru: bool, installed: &dyn Fn(&str) -> bool) -> CategorySpec {
    let recipes = TABLE
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('|').map(str::trim).collect();
            let [dimension, blocks, drops, features] = parts.as_slice() else { return None };
            let features: Vec<Feature> =
                features.split(';').filter_map(Feature::read).filter(|f| f.needs.as_deref().is_none_or(installed)).collect();
            recipe(ru, dimension, blocks, drops, &features)
        })
        .collect();
    CategorySpec {
        id: ID.to_owned(),
        title: if ru { "Генерация руд" } else { "Ore Generation" }.to_owned(),
        icon: Some(StackSpec::new("minecraft:diamond_ore", 1)),
        recipes,
        ..CategorySpec::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of<'a>(c: &'a CategorySpec, block: &str) -> &'a RecipeSpec {
        c.recipes.iter().find(|r| r.outputs[0].stack.key == block).unwrap()
    }

    #[test]
    fn every_line_of_the_table_reads() {
        let lines = TABLE.lines().filter(|l| !l.is_empty());
        for l in lines.clone() {
            let features = l.split('|').nth(3).unwrap();
            assert!(features.split(';').all(|f| Feature::read(f).is_some()), "{l}");
        }
        assert_eq!(category(false, &|_| true).recipes.len(), lines.count());
    }

    #[test]
    fn diamonds_are_deepest_down() {
        let c = category(false, &|_| false);
        let r = of(&c, "minecraft:diamond_ore");
        let keys: Vec<&str> = r.outputs.iter().map(|o| o.stack.key.as_str()).collect();
        assert_eq!(keys, ["minecraft:diamond_ore", "minecraft:deepslate_diamond_ore", "minecraft:diamond"]);
        assert_eq!(r.notes[0], "Overworld: Y -64 to 16");
        assert_eq!(r.notes[1], "Most common: Y -64");
        let chart = r.chart.as_ref().unwrap();
        assert_eq!((chart.from, chart.values.len()), (-64, 384));
        assert_eq!(chart.values[81], 0.0);
    }

    #[test]
    fn iron_has_two_best_heights_and_gold_more_in_badlands() {
        let c = category(false, &|_| false);
        let iron = &of(&c, "minecraft:iron_ore").notes;
        assert_eq!(iron[1], "Most common: Y 232, Y 16");
        assert_eq!(iron.last().unwrap(), "Large ore veins: Y -60 to -9");
        let gold = &of(&c, "minecraft:gold_ore").notes;
        assert_eq!(gold.last().unwrap(), "Badlands: about 50 veins a chunk (size 9), Y 32 to 256");
        assert_eq!(of(&c, "minecraft:emerald_ore").notes[0], "Overworld, Mountains: Y -16 to 319");
    }

    #[test]
    fn veins_a_mod_adds_need_the_mod() {
        // A mod's own ores are always here: JEI leaves out what it has no item for.
        let none = category(false, &|_| false);
        assert!(!of(&none, "minecraft:coal_ore").notes.iter().any(|n| n.starts_with("Rich")));
        let all = category(false, &|_| true);
        assert_eq!(of(&all, "minecraft:coal_ore").notes.last().unwrap(), "Rich veins: 1 vein in 32 chunks (size 24), Y 0 to 319");
        assert_eq!(all.recipes.len(), none.recipes.len());
    }
}
