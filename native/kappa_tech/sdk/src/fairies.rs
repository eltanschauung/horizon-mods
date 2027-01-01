//! The fairies a Fairy Jar holds, apart from the game, so it can be tested: those of Touhou Mobs
//! and Arcadian Dream, how rare each is, and what milking a jar of them gives.
//!
//! A jar holds fairies of one kind only, up to [`JAR_MAX`]. The rarer the fairy (by how often
//! Touhou Mobs spawns it), the more Fairy Milk each one gives and the sooner the Kappa Extractor
//! has milked the jar.

use crate::machines::JAR_OF_FAIRY;

/// The most fairies one jar holds.
pub const JAR_MAX: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Epic,
}

impl Rarity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
        }
    }

    /// The colour code a tooltip shows it in, as vanilla's item rarities.
    pub fn colour(self) -> &'static str {
        match self {
            Self::Common => "§f",
            Self::Uncommon => "§e",
            Self::Rare => "§b",
            Self::Epic => "§d",
        }
    }

    /// Fairy Milk each fairy of the jar gives at a milking.
    pub fn milk(self) -> u32 {
        match self {
            Self::Common | Self::Uncommon | Self::Rare => 1,
            Self::Epic => 2,
        }
    }

    /// The seconds a Kappa Extractor takes to milk a jar of them.
    pub fn seconds(self) -> u32 {
        match self {
            Self::Common => 60,
            Self::Uncommon => 50,
            Self::Rare => 40,
            Self::Epic => 30,
        }
    }
}

pub struct Fairy {
    /// The mob kind, as Touhou Mobs names it.
    pub kind: &'static str,
    pub name: &'static str,
    pub plural: &'static str,
    pub rarity: Rarity,
    /// The model layer Touhou Mobs registers the fairy's model as.
    pub layer: &'static str,
    /// Its texture, as Touhou Mobs draws it.
    pub sprite: &'static str,
    /// The jar's item model case: a kind with no picture of its own shows the nearest.
    pub shown: &'static str,
}

impl Fairy {
    /// "3 Ice Fairies", "1 Fairy".
    pub fn count_name(&self, count: u32) -> String {
        format!("{count} {}", if count == 1 { self.name } else { self.plural })
    }
}

/// Touhou Mobs' fairies, by how often it spawns them: the fairy 30, the ice and Nether fairies 20,
/// the moon fairy 10, the moon sunflower fairy 5 and the sunflower fairy 3.
pub const FAIRIES: &[Fairy] = &[
    Fairy {
        kind: "thmobs:fairy",
        name: "Fairy",
        plural: "Fairies",
        rarity: Rarity::Common,
        layer: "thmobs_native:kaguya_modelthfairy#main",
        sprite: "thmobs:entity/fairy_0",
        shown: "fairy",
    },
    Fairy {
        kind: "thmobs:ice_fairy",
        name: "Ice Fairy",
        plural: "Ice Fairies",
        rarity: Rarity::Uncommon,
        layer: "thmobs_native:jtg_modelthfairyice#main",
        sprite: "thmobs:entity/fairy_ice",
        shown: "ice_fairy",
    },
    Fairy {
        kind: "thmobs:nether_fairy",
        name: "Nether Fairy",
        plural: "Nether Fairies",
        rarity: Rarity::Uncommon,
        layer: "thmobs_native:jtg_modelthfairyjtg#main",
        sprite: "thmobs:entity/fairy_zombie",
        shown: "nether_fairy",
    },
    Fairy {
        kind: "thmobs:moon_fairy",
        name: "Moon Fairy",
        plural: "Moon Fairies",
        rarity: Rarity::Rare,
        layer: "thmobs_native:jtg_modelthfairyjtg#main",
        sprite: "thmobs:entity/fairy_end_0",
        shown: "moon_fairy",
    },
    Fairy {
        kind: "thmobs:moon_sunflower_fairy",
        name: "Moon Sunflower Fairy",
        plural: "Moon Sunflower Fairies",
        rarity: Rarity::Epic,
        layer: "thmobs_native:jtg_modelsunflowerfairyjtg#main",
        sprite: "thmobs:entity/fairy_sunflower_end",
        shown: "moon_sunflower_fairy",
    },
    Fairy {
        kind: "thmobs:sunflower_fairy",
        name: "Sunflower Fairy",
        plural: "Sunflower Fairies",
        rarity: Rarity::Epic,
        layer: "thmobs_native:kaguya_modelsunflowerfairy#main",
        sprite: "thmobs:entity/fairy_10",
        shown: "sunflower_fairy",
    },
    Fairy {
        kind: "thmobs:woodland_fairy",
        name: "Woodland Fairy",
        plural: "Woodland Fairies",
        rarity: Rarity::Common,
        layer: "thmobs_native:kaguya_modelthfairy#main",
        sprite: "thmobs:entity/fairy_0",
        shown: "fairy",
    },
    Fairy {
        kind: "thmobs:frost_fairy",
        name: "Frost Fairy",
        plural: "Frost Fairies",
        rarity: Rarity::Uncommon,
        layer: "thmobs_native:jtg_modelthfairyice#main",
        sprite: "thmobs:entity/fairy_ice",
        shown: "ice_fairy",
    },
    Fairy {
        kind: "arcadiandream:fairy",
        name: "Arcadian Fairy",
        plural: "Arcadian Fairies",
        rarity: Rarity::Common,
        layer: "thmobs_native:kaguya_modelthfairy#main",
        sprite: "thmobs:entity/fairy_0",
        shown: "fairy",
    },
    Fairy {
        kind: "arcadiandream:ice_fairy",
        name: "Arcadian Ice Fairy",
        plural: "Arcadian Ice Fairies",
        rarity: Rarity::Uncommon,
        layer: "thmobs_native:jtg_modelthfairyice#main",
        sprite: "thmobs:entity/fairy_ice",
        shown: "ice_fairy",
    },
    Fairy {
        kind: "arcadiandream:sunflower_fairy",
        name: "Arcadian Sunflower Fairy",
        plural: "Arcadian Sunflower Fairies",
        rarity: Rarity::Epic,
        layer: "thmobs_native:kaguya_modelsunflowerfairy#main",
        sprite: "thmobs:entity/fairy_10",
        shown: "sunflower_fairy",
    },
];

/// A mob kind as the game's hooks name it, without the `minecraft:` they put before a modded one.
pub fn bare(kind: &str) -> &str {
    kind.strip_prefix("minecraft:").filter(|k| k.contains(':')).unwrap_or(kind)
}

/// The fairy of mob kind `kind`: nothing else fits in a jar.
pub fn fairy(kind: &str) -> Option<&'static Fairy> {
    let kind = bare(kind);
    FAIRIES.iter().find(|f| f.kind == kind)
}

/// What catching a fairy of kind `caught` with a jar holding `held` (none for an empty jar) does.
#[derive(Debug, PartialEq, Eq)]
pub enum Catch {
    /// The jar now holds this many.
    Caught(u32),
    /// The jar holds another kind of fairy.
    OtherKind,
    /// The jar holds [`JAR_MAX`] already.
    Full,
}

pub fn catch(held: Option<(&Fairy, u32)>, caught: &Fairy) -> Catch {
    match held {
        None => Catch::Caught(1),
        Some((f, _)) if f.kind != caught.kind => Catch::OtherKind,
        Some((_, n)) if n >= JAR_MAX => Catch::Full,
        Some((_, n)) => Catch::Caught(n + 1),
    }
}

/// A jar of `count` fairies of `kind` as the extractor's queue and its file keep it:
/// `kappa_tech:jar_of_fairy|thmobs:ice_fairy|3`.
pub fn jar_code(fairy: &Fairy, count: u32) -> String {
    format!("{JAR_OF_FAIRY}|{}|{}", fairy.kind, count.clamp(1, JAR_MAX))
}

/// `code` with how many of its fairies are pacified, where any are: one part more.
pub fn with_calm(code: String, calm: u32) -> String {
    if calm == 0 { code } else { format!("{code}|{calm}") }
}

/// How many of a jar code's fairies are pacified.
pub fn calm_of(code: &str) -> u32 {
    let count = parse_jar(code).map_or(0, |(_, n)| n);
    code.split('|').nth(3).and_then(|n| n.parse().ok()).unwrap_or(0).min(count)
}

/// The fairies of a jar code; a bare Jar of Fairy, from before jars held kinds, is one fairy.
pub fn parse_jar(code: &str) -> Option<(&'static Fairy, u32)> {
    if code == JAR_OF_FAIRY {
        return Some((&FAIRIES[0], 1));
    }
    let mut parts = code.split('|');
    if parts.next()? != JAR_OF_FAIRY {
        return None;
    }
    let f = fairy(parts.next()?)?;
    let n = parts.next()?.parse::<u32>().ok()?.clamp(1, JAR_MAX);
    Some((f, n))
}

/// What milking a jar gives: Fairy Milk, and the seconds it takes.
pub fn milking(fairy: &Fairy, count: u32) -> (u32, u32) {
    (fairy.rarity.milk() * count.clamp(1, JAR_MAX), fairy.rarity.seconds())
}

/// A fairy leaves its jar after a milking once in this many milkings.
pub const LEAVES_ONE_IN: u64 = 12;

/// How many fairies of `count` a milking leaves in the jar, for the random number `roll`.
pub fn after_milking(count: u32, roll: u64) -> u32 {
    if roll % LEAVES_ONE_IN == 0 { count.saturating_sub(1) } else { count }
}

/// A random number, for [`after_milking`].
pub fn roll() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() >> 7
}

/// A jar's tooltip lines.
pub fn jar_lines(fairy: &Fairy, count: u32, calm: u32) -> Vec<String> {
    let (milk, secs) = milking(fairy, count);
    vec![
        format!("§7Holds {} ({count}/{JAR_MAX})", fairy.count_name(count)),
        format!("§7Rarity: {}{}", fairy.rarity.colour(), fairy.rarity.name()),
        format!("§7Kappa Extractor: {milk} Fairy Milk every {secs}s"),
        "§8Now and then one is milked dry and leaves the jar".to_owned(),
        format!("§7Pacified: {calm} of {count}"),
        "§8Use it in the air to give one a Pacifier".to_owned(),
        "§8Right-click a block to set the jar down, or sneaking to let one out".to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fairies_fit() {
        assert_eq!(fairy("minecraft:thmobs:ice_fairy").map(|f| f.name), Some("Ice Fairy"));
        assert!(fairy("thmobs:sunflower_fairy").is_some());
        assert!(fairy("arcadiandream:fairy").is_some_and(|f| f.shown == "fairy"));
        assert!(fairy("thmobs:frost_fairy").is_some() && fairy("arcadiandream:ice_fairy").is_some());
        assert!(fairy("minecraft:thmobs:cirno").is_none());
        assert!(fairy("minecraft:chicken").is_none());
        assert!(fairy("minecraft:thmobs:phantom").is_none());
    }

    #[test]
    fn a_jar_holds_one_kind_and_no_more_than_eight() {
        let ice = fairy("thmobs:ice_fairy").unwrap();
        let moon = fairy("thmobs:moon_fairy").unwrap();
        assert_eq!(catch(None, ice), Catch::Caught(1));
        assert_eq!(catch(Some((ice, 3)), ice), Catch::Caught(4));
        assert_eq!(catch(Some((ice, 3)), moon), Catch::OtherKind);
        assert_eq!(catch(Some((ice, JAR_MAX)), ice), Catch::Full);
    }

    #[test]
    fn rarer_fairies_give_more_milk_sooner() {
        let common = fairy("thmobs:fairy").unwrap();
        let epic = fairy("thmobs:sunflower_fairy").unwrap();
        assert_eq!(milking(common, 1), (1, 60));
        assert_eq!(milking(common, 8), (8, 60));
        assert_eq!(milking(epic, 2), (4, 30));
        // A milking in twelve leaves one fairy less; the last leaves the jar empty.
        assert_eq!((after_milking(3, 12), after_milking(3, 13), after_milking(1, 24)), (2, 3, 0));
        let mut last = (0, u32::MAX);
        for r in [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Epic] {
            assert!(r.milk() >= last.0 && r.seconds() < last.1, "{r:?}");
            last = (r.milk(), r.seconds());
        }
    }

    #[test]
    fn jar_codes_survive_a_round_trip() {
        let f = fairy("thmobs:moon_sunflower_fairy").unwrap();
        let code = jar_code(f, 5);
        assert_eq!(code, "kappa_tech:jar_of_fairy|thmobs:moon_sunflower_fairy|5");
        let (g, n) = parse_jar(&code).unwrap();
        assert_eq!((g.kind, n), (f.kind, 5));
        assert_eq!(parse_jar(JAR_OF_FAIRY).map(|(f, n)| (f.kind, n)), Some(("thmobs:fairy", 1)));
        assert!(parse_jar("kappa_tech:jar_of_fairy|minecraft:pig|2").is_none());
        assert!(parse_jar("kappa_tech:fairy_milk").is_none());
        assert_eq!(parse_jar("kappa_tech:jar_of_fairy|thmobs:fairy|99").map(|(_, n)| n), Some(JAR_MAX));
    }

    #[test]
    fn a_jar_code_keeps_who_is_pacified() {
        let f = fairy("arcadiandream:fairy").unwrap();
        let code = with_calm(jar_code(f, 5), 2);
        assert_eq!((code.as_str(), calm_of(&code)), ("kappa_tech:jar_of_fairy|arcadiandream:fairy|5|2", 2));
        assert_eq!(parse_jar(&code).map(|(f, n)| (f.kind, n)), Some(("arcadiandream:fairy", 5)));
        assert_eq!(with_calm(jar_code(f, 5), 0), jar_code(f, 5));
        assert_eq!((calm_of(&jar_code(f, 5)), calm_of(&with_calm(jar_code(f, 1), 4))), (0, 1));
    }

    #[test]
    fn every_fairy_has_its_own_model_case_and_a_layer() {
        for f in FAIRIES {
            assert!(f.layer.starts_with("thmobs_native:") && f.layer.ends_with("#main"), "{}", f.kind);
            assert!(f.sprite.starts_with("thmobs:entity/"), "{}", f.kind);
            assert_eq!(FAIRIES.iter().filter(|g| g.kind == f.kind).count(), 1);
            let model = format!("{}/assets/kappa_tech/models/item/jar_of_fairy/{}.json", env!("CARGO_MANIFEST_DIR"), f.shown);
            assert!(std::path::Path::new(&model).exists(), "{model}");
        }
    }
}
