//! Every Lunatic character's flight: how fast they fly, and their heart (its kind, how much PE it
//! holds, and its special).

/// How a heart fills: (seconds from empty to full, seconds after the last spend before it fills).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Quick,
    Balanced,
    Capacity,
    /// The better hearts of each kind: better at what they do, and never with a special.
    Swift,
    Steady,
    Deep,
    /// Heavier than Capacity: more PE, slower to fill.
    Heavy,
    /// The most PE of all, and a terrible fill whatever happens.
    SuperHeavy,
    /// A fairy's light heart: running it dry changes nothing (no lockout, no faster fill).
    Fairy,
}

impl Kind {
    pub fn fill_seconds(self) -> f32 {
        match self {
            Kind::Quick => 10.0,
            Kind::Balanced => 20.0,
            Kind::Capacity => 35.0,
            Kind::Swift => 7.0,
            Kind::Steady => 15.0,
            Kind::Deep => 28.0,
            Kind::Heavy => 50.0,
            Kind::SuperHeavy => 80.0,
            Kind::Fairy => 10.0,
        }
    }

    pub fn wait_seconds(self) -> f32 {
        match self {
            Kind::Quick => 2.0,
            Kind::Balanced => 4.0,
            Kind::Capacity => 7.0,
            Kind::Swift => 1.5,
            Kind::Steady => 3.0,
            Kind::Deep => 5.0,
            Kind::Heavy => 9.0,
            Kind::SuperHeavy => 12.0,
            Kind::Fairy => 2.0,
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Kind::Quick,
            2 => Kind::Capacity,
            3 => Kind::Swift,
            4 => Kind::Steady,
            5 => Kind::Deep,
            6 => Kind::Heavy,
            7 => Kind::SuperHeavy,
            8 => Kind::Fairy,
            _ => Kind::Balanced,
        }
    }

    /// How much faster a Redline heart of this kind fills after running dry: light and middle
    /// hearts no faster than usual (it only spares them the lockout), Capacity hearts far faster,
    /// Heavy ones more, Super Heavy ones not at all.
    pub fn redline(self) -> f32 {
        match self {
            Kind::Capacity | Kind::Deep => 2.5,
            Kind::Heavy => 3.0,
            _ => 1.0,
        }
    }

    /// Whether running dry locks it a while: not a fairy's.
    pub fn locks(self) -> bool {
        self != Kind::Fairy
    }

    /// The better kinds, and fairies', never carry a special.
    #[cfg(test)]
    pub fn plain(self) -> bool {
        matches!(self, Kind::Swift | Kind::Steady | Kind::Deep | Kind::Fairy)
    }
}

/// A heart's special.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    None,
    /// Run dry: no lockout, and it fills twice as fast until full.
    Redline,
    /// Danmaku and spell cards strike harder.
    Danmaku,
    /// Kappa Tech's FE costs less.
    Fe,
    /// VEXP goes further in heart flight, and a broom is faster.
    Vexp,
    /// Alice's own: her dolls' PE and FE last longer.
    Puppeteer,
    /// Patchouli's own: danmaku and spell cards fly farther.
    Range,
}

impl Special {
    pub fn name(self) -> &'static str {
        match self {
            Special::None => "",
            Special::Redline => "Redline",
            Special::Danmaku => "Danmaku",
            Special::Fe => "FE",
            Special::Vexp => "VEXP",
            Special::Puppeteer => "Puppeteer",
            Special::Range => "Range",
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Special::Redline,
            2 => Special::Danmaku,
            3 => Special::Fe,
            4 => Special::Vexp,
            5 => Special::Puppeteer,
            6 => Special::Range,
            _ => Special::None,
        }
    }

    /// What the special is worth: the danmaku bonus, the FE saving, the VEXP bonus.
    pub fn share(self) -> f32 {
        match self {
            Special::Danmaku => 0.10,
            Special::Fe | Special::Vexp => 0.25,
            Special::Puppeteer | Special::Range => 0.5,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub speed: f32,
    pub kind: Kind,
    pub max: f32,
    pub special: Special,
    /// Seconds off the wait after a spend before the heart fills (Tewi's luck).
    pub wait_less: f32,
}

/// Which character is which, for what Flight itself does with it: the rabbits' charged leap and
/// Tewi's heart. Their perks are Lunatic's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Perk {
    #[default]
    None,
    Tewi,
    Reisen,
    Kaguya,
    Mokou,
    Momiji,
    Shion,
    Meiling,
}

impl Perk {
    pub fn of(character: Option<&str>) -> Self {
        match character {
            Some("lunatic:inaba_tewi") => Perk::Tewi,
            Some("lunatic:reisen_udongein_inaba") => Perk::Reisen,
            Some("lunatic:houraisan_kaguya") => Perk::Kaguya,
            Some("lunatic:fujiwara_no_mokou") => Perk::Mokou,
            Some("lunatic:inubashiri_momiji") => Perk::Momiji,
            Some("lunatic:yorigami_shion") => Perk::Shion,
            Some("lunatic:hong_meiling") => Perk::Meiling,
            _ => Perk::None,
        }
    }

    pub fn rabbit(self) -> bool {
        matches!(self, Perk::Tewi | Perk::Reisen)
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Perk::Tewi,
            2 => Perk::Reisen,
            3 => Perk::Kaguya,
            4 => Perk::Mokou,
            5 => Perk::Momiji,
            6 => Perk::Shion,
            7 => Perk::Meiling,
            _ => Perk::None,
        }
    }
}

impl Stats {
    /// PE a second, filling.
    pub fn rate(&self) -> f32 {
        self.max / self.kind.fill_seconds()
    }
}

/// A player with no Lunatic character.
pub const DEFAULT: Stats = Stats {
    speed: 1.0,
    kind: Kind::Balanced,
    max: 20.0,
    special: Special::None,
    wait_less: 0.0,
};

use Kind::*;
use Special::{Danmaku, Fe, Puppeteer, Range, Redline, Vexp};

/// (character, speed, heart, PE, special), as approved.
pub const ROSTER: [(&str, f32, Kind, f32, Special); 47] = [
    ("lunatic:hakurei_reimu", 1.00, Balanced, 22.0, Danmaku),
    ("lunatic:kirisame_marisa", 1.20, Quick, 16.0, Danmaku),
    ("lunatic:kazami_yuuka", 0.85, Deep, 38.0, Special::None),
    ("lunatic:alice_margatroid", 0.95, Balanced, 24.0, Puppeteer),
    ("lunatic:daiyousei", 1.05, Fairy, 14.0, Special::None),
    ("lunatic:cirno", 1.05, Fairy, 12.0, Special::None),
    ("lunatic:hong_meiling", 0.90, Capacity, 30.0, Redline),
    ("lunatic:koakuma", 1.10, Balanced, 18.0, Vexp),
    ("lunatic:patchouli_knowledge", 0.80, SuperHeavy, 60.0, Range),
    ("lunatic:izayoi_sakuya", 1.15, Swift, 20.0, Special::None),
    ("lunatic:remilia_scarlet", 1.15, Steady, 28.0, Special::None),
    ("lunatic:flandre_scarlet", 1.10, Quick, 20.0, Danmaku),
    (
        "lunatic:letty_whiterock",
        0.85,
        Capacity,
        28.0,
        Special::None,
    ),
    ("lunatic:chen", 1.15, Swift, 14.0, Special::None),
    ("lunatic:konpaku_youmu", 1.10, Swift, 18.0, Special::None),
    ("lunatic:saigyouji_yuyuko", 0.85, SuperHeavy, 55.0, Vexp),
    ("lunatic:yakumo_ran", 1.05, Steady, 28.0, Special::None),
    ("lunatic:yakumo_yukari", 0.95, Deep, 42.0, Special::None),
    ("lunatic:wriggle_nightbug", 1.05, Quick, 14.0, Special::None),
    ("lunatic:inaba_tewi", 1.00, Heavy, 44.0, Redline),
    (
        "lunatic:reisen_udongein_inaba",
        1.05,
        Balanced,
        20.0,
        Danmaku,
    ),
    ("lunatic:houraisan_kaguya", 0.90, Deep, 34.0, Special::None),
    ("lunatic:fujiwara_no_mokou", 1.05, Capacity, 30.0, Redline),
    ("lunatic:ibuki_suika", 0.85, Heavy, 46.0, Redline),
    ("lunatic:shameimaru_aya", 1.25, Swift, 20.0, Special::None),
    ("lunatic:kawashiro_nitori", 0.90, Balanced, 22.0, Fe),
    ("lunatic:inubashiri_momiji", 1.10, Balanced, 18.0, Redline),
    ("lunatic:kochiya_sanae", 1.00, Balanced, 22.0, Danmaku),
    ("lunatic:nagae_iku", 1.05, Steady, 24.0, Special::None),
    ("lunatic:hinanawi_tenshi", 0.90, Capacity, 32.0, Redline),
    (
        "lunatic:komeiji_satori",
        0.90,
        Balanced,
        22.0,
        Special::None,
    ),
    ("lunatic:komeiji_koishi", 1.10, Balanced, 18.0, Redline),
    ("lunatic:miyako_yoshika", 0.80, Capacity, 30.0, Redline),
    ("lunatic:kaku_seiga", 1.00, Balanced, 24.0, Special::None),
    ("lunatic:ibaraki_kasen", 0.95, Steady, 26.0, Special::None),
    ("lunatic:houjuu_nue", 1.15, Quick, 18.0, Danmaku),
    (
        "lunatic:minamitsu_murasa",
        1.00,
        Balanced,
        22.0,
        Special::None,
    ),
    ("lunatic:yorigami_shion", 0.80, Balanced, 12.0, Redline),
    ("lunatic:yorigami_joon", 1.05, Balanced, 26.0, Vexp),
    ("lunatic:clownpiece", 1.10, Fairy, 14.0, Special::None),
    ("lunatic:junko", 1.00, Heavy, 48.0, Danmaku),
    ("lunatic:kudamaki_tsukasa", 1.05, Quick, 16.0, Special::None),
    ("lunatic:rumia", 1.00, Quick, 14.0, Special::None),
    ("lunatic:yagokoro_eirin", 0.95, Deep, 40.0, Special::None),
    ("lunatic:moriya_suwako", 0.90, Heavy, 44.0, Special::None),
    ("lunatic:tatara_kogasa", 1.05, Balanced, 18.0, Special::None),
    ("lunatic:kijin_seija", 1.15, Quick, 16.0, Special::None),
];

/// What a heart with no special holds over the roster's PE, and so fills faster by too: a little
/// better all round than one of its kind with a special.
pub const PLAIN_BONUS: f32 = 1.1;

pub fn stats(character: Option<&str>) -> Stats {
    character
        .and_then(|c| ROSTER.iter().find(|r| r.0 == c))
        .map(|&(_, speed, kind, max, special)| Stats {
            speed,
            kind,
            max: if special == Special::None { (max * PLAIN_BONUS).round() } else { max },
            special,
            wait_less: if Perk::of(character) == Perk::Tewi { 1.0 } else { 0.0 },
        })
        .unwrap_or(DEFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_is_in_range_and_listed_once() {
        for (i, r) in ROSTER.iter().enumerate() {
            assert!((0.80..=1.25).contains(&r.1), "{}", r.0);
            assert!(r.3 >= 10.0 && r.3 <= 60.0, "{}", r.0);
            assert!(
                !r.2.plain() || r.4 == Special::None,
                "{}: the better hearts have no special",
                r.0
            );
            assert!(
                r.4 != Redline || matches!(r.2, Balanced | Capacity | Heavy),
                "{}: Redline on Balanced, Capacity or Heavy",
                r.0
            );
            assert!(
                r.4 != Fe || r.0 == "lunatic:kawashiro_nitori",
                "{}: FE is Nitori's",
                r.0
            );
            assert!(
                r.4 != Puppeteer || r.0 == "lunatic:alice_margatroid",
                "{}: Puppeteer is Alice's",
                r.0
            );
            assert!(
                r.4 != Range || r.0 == "lunatic:patchouli_knowledge",
                "{}: Range is Patchouli's",
                r.0
            );
            assert!(!ROSTER[..i].iter().any(|o| o.0 == r.0), "{} twice", r.0);
        }
    }

    #[test]
    fn aya_is_fastest_and_strangers_are_plain() {
        assert_eq!(stats(Some("lunatic:shameimaru_aya")).speed, 1.25);
        let better = |k: Kind, base: Kind| {
            k.fill_seconds() < base.fill_seconds() && k.wait_seconds() < base.wait_seconds()
        };
        assert!(better(Swift, Quick) && better(Steady, Balanced) && better(Deep, Capacity));
        assert_eq!(stats(None), DEFAULT);
        assert_eq!(stats(Some("lunatic:nobody")), DEFAULT);
        assert!((stats(Some("lunatic:hakurei_reimu")).rate() - 1.1).abs() < 1e-4);
    }

    #[test]
    fn codes_round_trip() {
        for k in [
            Quick, Balanced, Capacity, Swift, Steady, Deep, Heavy, SuperHeavy, Fairy,
        ] {
            assert_eq!(Kind::from_code(k.code()), k);
        }
        for s in [Special::None, Redline, Danmaku, Fe, Vexp, Puppeteer, Range] {
            assert_eq!(Special::from_code(s.code()), s);
        }
    }
}

#[cfg(test)]
mod perk_tests {
    use super::*;

    #[test]
    fn the_rabbits_have_their_perks() {
        assert_eq!(Perk::of(Some("lunatic:inaba_tewi")), Perk::Tewi);
        assert!(Perk::of(Some("lunatic:reisen_udongein_inaba")).rabbit());
        assert!(!Perk::of(Some("lunatic:cirno")).rabbit());
        assert_eq!(stats(Some("lunatic:inaba_tewi")).wait_less, 1.0);
        assert_eq!(stats(Some("lunatic:reisen_udongein_inaba")).wait_less, 0.0);
        for p in [Perk::None, Perk::Tewi, Perk::Reisen, Perk::Kaguya, Perk::Mokou, Perk::Momiji, Perk::Shion] {
            assert_eq!(Perk::from_code(p.code()), p);
        }
    }
}
