// Private inputs. Registering these as public recipes lets the vanilla menu,
// automation and other recipe pickers bypass the crafting player's eligibility.
use mod_api::serde_json::{self, Value};
use std::sync::LazyLock;

struct Pattern {
    id: &'static str,
    width: usize,
    cells: Vec<String>,
    result: String,
    count: u32,
}

impl Pattern {
    fn parse(id: &'static str, json: &str) -> Self {
        let v: Value = serde_json::from_str(json).expect("bundled character recipe");
        let mut cells = Vec::new();
        let mut width = 0;
        if let Some(rows) = v["pattern"].as_array() {
            for row in rows {
                let row = row.as_str().unwrap();
                width = row.len();
                cells.extend(row.chars().map(|c| {
                    if c == ' ' {
                        String::new()
                    } else {
                        v["key"][c.to_string()].as_str().unwrap().to_owned()
                    }
                }));
            }
        } else {
            cells.extend(
                v["ingredients"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| i.as_str().unwrap().to_owned()),
            );
        }
        Self {
            id,
            width,
            cells,
            result: v["result"]["id"].as_str().unwrap().into(),
            count: v["result"]["count"].as_u64().unwrap_or(1) as u32,
        }
    }

    fn matches(
        &self,
        grid: &[&str],
        n: usize,
        filled: usize,
        tag: &impl Fn(&str, &str) -> bool,
    ) -> bool {
        if self.width == 0 {
            // Both shapeless recipes have two exact item IDs.
            return filled == 2 && self.cells.iter().all(|key| grid.contains(&key.as_str()));
        }
        let w = self.width;
        let h = self.cells.len() / w;
        if w > n || h > n || self.cells.iter().filter(|s| !s.is_empty()).count() != filled {
            return false;
        }
        for y in 0..=n - h {
            for x in 0..=n - w {
                for flip in [false, true] {
                    if self.cells.iter().enumerate().all(|(i, key)| {
                        let col = if flip { w - 1 - i % w } else { i % w };
                        let item = grid[(y + i / w) * n + x + col];
                        key.strip_prefix('#')
                            .map_or_else(|| key == item, |k| !item.is_empty() && tag(k, item))
                    }) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

pub fn lookup(
    character: &str,
    race: &str,
    grid: &[&str],
    n: usize,
    tag: impl Fn(&str, &str) -> bool,
) -> Option<(&'static str, &'static str, u32)> {
    if !(2..=3).contains(&n) || grid.len() != n * n {
        return None;
    }
    let filled = grid.iter().filter(|i| !i.is_empty()).count();
    if filled == 0 {
        return None;
    }
    for set in crate::sets::SETS {
        if !crate::is_for(set, Some(character), race) {
            continue;
        }
        for r in PATTERNS
            .iter()
            .filter(|p| crate::set_of(p.id) == Some(set.name))
        {
            if r.matches(grid, n, filled, &tag) {
                return Some((r.id, &r.result, r.count));
            }
        }
    }
    None
}

#[cfg(test)]
#[test]
fn all_discounts_are_private() {
    assert_eq!(PATTERNS.len(), crate::sets::MADE.len());
    for p in PATTERNS.iter() {
        let mut g = [""; 9];
        for (i, item) in p.cells.iter().enumerate() {
            let w = p.width.max(1);
            g[i / w * 3 + i % w] = if item == "#minecraft:wool" {
                "minecraft:red_wool"
            } else {
                item
            };
        }
        let run = |who, race| {
            lookup(who, race, &g, 3, |k, v| {
                k == "minecraft:wool" && v == "minecraft:red_wool"
            })
        };
        let kappa = p.id.contains(":kawashiro_nitori/");
        assert!(run("lunatic:cirno", "fairy").is_none());
        assert!(run("lunatic:other", "not_kappa").is_none());
        let owner = if kappa {
            run("lunatic:other", "youkai, Kappa")
        } else {
            run("lunatic:alice_margatroid", "magician")
        };
        assert_eq!(owner, Some((p.id, p.result.as_str(), p.count)));
    }
}

#[cfg(test)]
#[test]
fn shapeless_inventory_and_extra_inputs() {
    let check = |race, grid: &[&str]| lookup("lunatic:other", race, grid, 2, |_, _| false);
    let mut grid = ["minecraft:gold_ingot", "", "", "minecraft:iron_ingot"];
    assert_eq!(check("youkai,kappa", &grid).unwrap().2, 2);
    assert!(check("youkai", &grid).is_none());
    grid[1] = "minecraft:stone";
    assert!(check("kappa", &grid).is_none());
}

static PATTERNS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    vec![
        Pattern::parse(
            "character_recipes:alice_margatroid/alice_doll",
            include_str!("discounts/alice_margatroid/alice_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/aya_doll",
            include_str!("discounts/alice_margatroid/aya_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/diamond_horai_doll",
            include_str!("discounts/alice_margatroid/diamond_horai_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/doll_core",
            include_str!("discounts/alice_margatroid/doll_core.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/eirin_doll",
            include_str!("discounts/alice_margatroid/eirin_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/germany_doll",
            include_str!("discounts/alice_margatroid/germany_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/goliath_doll",
            include_str!("discounts/alice_margatroid/goliath_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/grand_guignol_doll",
            include_str!("discounts/alice_margatroid/grand_guignol_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/horai_doll",
            include_str!("discounts/alice_margatroid/horai_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/joon_doll",
            include_str!("discounts/alice_margatroid/joon_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/marisa_doll",
            include_str!("discounts/alice_margatroid/marisa_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/moscow_doll",
            include_str!("discounts/alice_margatroid/moscow_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/netherite_goliath_doll",
            include_str!("discounts/alice_margatroid/netherite_goliath_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/netherite_horai_doll",
            include_str!("discounts/alice_margatroid/netherite_horai_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/ooedo_doll",
            include_str!("discounts/alice_margatroid/ooedo_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/patchouli_doll",
            include_str!("discounts/alice_margatroid/patchouli_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/reimu_doll",
            include_str!("discounts/alice_margatroid/reimu_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/russia_doll",
            include_str!("discounts/alice_margatroid/russia_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/shanghai_doll",
            include_str!("discounts/alice_margatroid/shanghai_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/wakasagi_doll",
            include_str!("discounts/alice_margatroid/wakasagi_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/yukari_doll",
            include_str!("discounts/alice_margatroid/yukari_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:alice_margatroid/yuuka_doll",
            include_str!("discounts/alice_margatroid/yuuka_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/advanced_pipe_upgrade",
            include_str!("discounts/kawashiro_nitori/advanced_pipe_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/basic_pipe_upgrade",
            include_str!("discounts/kawashiro_nitori/basic_pipe_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/camera_extension",
            include_str!("discounts/kawashiro_nitori/camera_extension.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/diamond_to_obsidian_chest_upgrade",
            include_str!("discounts/kawashiro_nitori/diamond_to_obsidian_chest_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/doll_charger",
            include_str!("discounts/kawashiro_nitori/doll_charger.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/fairy_jar",
            include_str!("discounts/kawashiro_nitori/fairy_jar.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/giga_kappa_cell",
            include_str!("discounts/kawashiro_nitori/giga_kappa_cell.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/giga_kappa_drive",
            include_str!("discounts/kawashiro_nitori/giga_kappa_drive.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/gold_to_diamond_chest_upgrade",
            include_str!("discounts/kawashiro_nitori/gold_to_diamond_chest_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/improved_pipe_upgrade",
            include_str!("discounts/kawashiro_nitori/improved_pipe_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/iron_to_gold_chest_upgrade",
            include_str!("discounts/kawashiro_nitori/iron_to_gold_chest_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_alloy",
            include_str!("discounts/kawashiro_nitori/kappa_alloy.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_boiler",
            include_str!("discounts/kawashiro_nitori/kappa_boiler.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_cell",
            include_str!("discounts/kawashiro_nitori/kappa_cell.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_drive",
            include_str!("discounts/kawashiro_nitori/kappa_drive.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_energy_pipe",
            include_str!("discounts/kawashiro_nitori/kappa_energy_pipe.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_extractor",
            include_str!("discounts/kawashiro_nitori/kappa_extractor.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_gas_pipe",
            include_str!("discounts/kawashiro_nitori/kappa_gas_pipe.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_guide",
            include_str!("discounts/kawashiro_nitori/kappa_guide.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_item_pipe",
            include_str!("discounts/kawashiro_nitori/kappa_item_pipe.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_network_cable",
            include_str!("discounts/kawashiro_nitori/kappa_network_cable.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_server",
            include_str!("discounts/kawashiro_nitori/kappa_server.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_terminal",
            include_str!("discounts/kawashiro_nitori/kappa_terminal.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/kappa_wrench",
            include_str!("discounts/kawashiro_nitori/kappa_wrench.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/metallurgic_infuser",
            include_str!("discounts/kawashiro_nitori/metallurgic_infuser.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/moisture_turbine",
            include_str!("discounts/kawashiro_nitori/moisture_turbine.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/netherite_chest_upgrade",
            include_str!("discounts/kawashiro_nitori/netherite_chest_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/nitori_doll",
            include_str!("discounts/kawashiro_nitori/nitori_doll.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/pe_apple",
            include_str!("discounts/kawashiro_nitori/pe_apple.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/pe_generator_balanced",
            include_str!("discounts/kawashiro_nitori/pe_generator_balanced.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/pe_generator_capacity",
            include_str!("discounts/kawashiro_nitori/pe_generator_capacity.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/pe_generator_recharge",
            include_str!("discounts/kawashiro_nitori/pe_generator_recharge.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/remote_controller",
            include_str!("discounts/kawashiro_nitori/remote_controller.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/remote_receiver",
            include_str!("discounts/kawashiro_nitori/remote_receiver.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/solar_generator",
            include_str!("discounts/kawashiro_nitori/solar_generator.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/ultimate_pipe_upgrade",
            include_str!("discounts/kawashiro_nitori/ultimate_pipe_upgrade.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/upgraded_kappa_cell",
            include_str!("discounts/kawashiro_nitori/upgraded_kappa_cell.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/upgraded_kappa_drive",
            include_str!("discounts/kawashiro_nitori/upgraded_kappa_drive.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/vexp_converter",
            include_str!("discounts/kawashiro_nitori/vexp_converter.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/wind_generator",
            include_str!("discounts/kawashiro_nitori/wind_generator.json"),
        ),
        Pattern::parse(
            "character_recipes:kawashiro_nitori/wood_to_iron_chest_upgrade",
            include_str!("discounts/kawashiro_nitori/wood_to_iron_chest_upgrade.json"),
        ),
    ]
});
