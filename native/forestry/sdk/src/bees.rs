//! Bees as items: a drone, princess or queen keeps its bee in `minecraft:custom_data` (see
//! [`Bee::to_nbt`]), names its species in `minecraft:custom_model_data` for its icon, and is named
//! as Forestry names it (`Forest Drone`). A bee item with no bee in it (the creative tab's) is a
//! pristine Forest bee.

use mod_api::{ClientHost, Compound, Host, ItemPart, ItemStack, Tag, Text, TooltipEvent};

use crate::genetics::*;
use crate::species::{FERTILITY, FLOWERING, FLOWERS, LIFESPAN, SPEED, TERRITORY, TOLERANCE};

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

/// The bee in a bee item, and which kind it is.
pub fn bee_of(host: &dyn Host, stack: &ItemStack) -> Option<(Kind, Bee)> {
    let kind = Kind::of_item(&stack.item().id(host))?;
    let data = stack.components().and_then(|c| {
        let n = c.as_nbt();
        match n.get(&key(n, "minecraft:custom_data")) {
            Some(Tag::Compound(data)) => Bee::from_nbt(data),
            _ => None,
        }
    });
    Some((kind, data.unwrap_or_else(|| Bee::of_species(0))))
}

/// The components that make a bee item of `kind` hold `bee`.
pub fn bee_patch(host: &dyn Host, kind: Kind, bee: &Bee) -> Option<Compound> {
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(bee.to_nbt()));
    let mut model = Compound::new();
    model.insert("strings".into(), Tag::List(vec![Tag::String(bee.genome.species().uid.into())]));
    patch.insert("minecraft:custom_model_data".into(), Tag::Compound(model));
    let name = host.text_to_nbt(&Text::literal(bee.display_name(kind))).ok()?;
    patch.insert("minecraft:item_name".into(), name);
    Some(patch)
}

/// `count` bee items of `kind` holding `bee`.
pub fn bee_stack(host: &dyn Host, kind: Kind, bee: &Bee, count: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(kind.item()).ok()?)?;
    let mut stack = ItemStack::new(item, count.max(1))?;
    stack.apply_components(&bee_patch(host, kind, bee)?).ok()?;
    Some(stack)
}

fn tolerance_text(t: u8) -> String {
    TOLERANCE[usize::from(t)].0.to_owned()
}

/// What Forestry's bee tooltip says: the stock, and (once analyzed) the active alleles.
pub fn lines(kind: Kind, bee: &Bee) -> Vec<String> {
    let mut out = Vec::new();
    let g = &bee.genome;
    if kind != Kind::Drone {
        out.push(if bee.pristine { "§6Pristine Stock".to_owned() } else { format!("§cIgnoble Stock (generation {})", bee.generation) });
    }
    if kind == Kind::Queen {
        out.push(format!("§7Health: {} / {}", bee.health, bee.max_health));
        if let Some(mate) = &bee.mate {
            out.push(format!("§7Mated with a {} drone", mate.species().name));
        }
    }
    if !bee.analyzed {
        out.push("§7§o<unknown genome>".to_owned());
        return out;
    }
    let (one, two) = (g.species(), g.secondary_species());
    out.push(if one.uid == two.uid {
        format!("§e{} §7({} {})", one.name, one.branch, one.binomial)
    } else {
        format!("§e{}-{} Hybrid", one.name, two.name)
    });
    let a = |c: usize| usize::from(g.active(c));
    out.push(format!("§7Speed: {}  Lifespan: {}", SPEED[a(C_SPEED)].0, LIFESPAN[a(C_LIFESPAN)].0));
    out.push(format!("§7Fertility: {}  Flowering: {}", FERTILITY[a(C_FERTILITY)].1, FLOWERING[a(C_FLOWERING)].0));
    out.push(format!(
        "§7Temperature: {} ({})",
        TEMPERATURES[usize::from(one.temperature)],
        tolerance_text(g.active(C_TEMPERATURE_TOLERANCE))
    ));
    out.push(format!("§7Humidity: {} ({})", HUMIDITIES[usize::from(one.humidity)], tolerance_text(g.active(C_HUMIDITY_TOLERANCE))));
    out.push(format!("§7Flowers: {}  Territory: {}", FLOWERS[a(C_FLOWER_PROVIDER)].0, TERRITORY[a(C_TERRITORY)].0));
    let mut traits = Vec::new();
    if g.flag(C_NOCTURNAL) {
        traits.push("Nocturnal");
    }
    if g.flag(C_TOLERANT_FLYER) {
        traits.push("Tolerant Flyer");
    }
    if g.flag(C_CAVE_DWELLING) {
        traits.push("Cave Dwelling");
    }
    if !traits.is_empty() {
        out.push(format!("§7{}", traits.join(", ")));
    }
    out
}

pub const BEEALYZER: &str = "forestry:beealyzer";

/// The tooltips of the bee items and the few others that need one.
pub struct Tooltips;

impl ItemPart for Tooltips {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::Tooltip), Some(mod_api::HookId::UseItem)]
    }
    fn use_item(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<mod_api::InteractionResult> {
        let mod_api::HostSide::Server(host) = host else { return None };
        if event.hand != mod_api::Hand::Main || event.stack.item().id(host) != BEEALYZER {
            return None;
        }
        crate::analyze(host, event.player)
    }
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        if let Some((kind, bee)) = bee_of(host, event.stack) {
            for line in lines(kind, &bee) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        let id = event.stack.item().id(host);
        if let Some(line) = crate::tooltip_for(&id) {
            event.lines.push((Text::literal(format!("§7{line}")), u32::MAX));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unanalyzed_bee_hides_its_genome() {
        let bee = Bee::of_species(species_index("meadows").unwrap());
        let l = lines(Kind::Princess, &bee);
        assert!(l.iter().any(|s| s.contains("Pristine")));
        assert!(l.iter().any(|s| s.contains("unknown genome")));
        let mut known = bee.clone();
        known.analyzed = true;
        let l = lines(Kind::Drone, &known);
        assert!(l.iter().any(|s| s.contains("Meadows")));
        assert!(l.iter().any(|s| s.contains("Speed: Slowest")));
        assert!(!l.iter().any(|s| s.contains("Stock")));
    }

    #[test]
    fn a_hybrid_says_so() {
        let mut bee = Bee::of_species(species_index("forest").unwrap());
        bee.genome.0[C_SPECIES][1] = species_index("modest").unwrap() as u8;
        bee.analyzed = true;
        assert!(lines(Kind::Drone, &bee).iter().any(|s| s.contains("Forest-Modest Hybrid")));
    }
}
