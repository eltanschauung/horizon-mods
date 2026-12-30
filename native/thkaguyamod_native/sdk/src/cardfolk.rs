//! Whose spell card is whose. Cast by the character it belongs to, a card hits a tenth harder; by
//! one of the same class (Lunatic's races) or faith as she is, a twentieth.

use mod_api::ServerHost;

const OWN: f32 = 1.10;
const SHARED: f32 = 1.05;
/// Lunatic's tag with a player's character's name, spaces as `_`.
const CHARACTER_TAG: &str = "lunatic.character.";

struct Who {
    id: &'static str,
    /// As in the tag; empty for those nobody plays.
    name: &'static str,
    classes: &'static [&'static str],
    faith: &'static str,
}

const FOLK: &[Who] = &[
    Who { id: "hakurei_reimu", name: "Hakurei_Reimu", classes: &["human", "miko"], faith: "hakurei" },
    Who { id: "kirisame_marisa", name: "Kirisame_Marisa", classes: &["human", "magician", "western_magician"], faith: "" },
    Who { id: "kazami_yuuka", name: "Kazami_Yuuka", classes: &["youkai"], faith: "" },
    Who { id: "alice_margatroid", name: "Alice_Margatroid", classes: &["magician", "youkai", "puppeteer", "former_human"], faith: "" },
    Who { id: "daiyousei", name: "Daiyousei", classes: &["fairy", "flower_fairy", "youkai"], faith: "" },
    Who { id: "rumia", name: "Rumia", classes: &["youkai"], faith: "" },
    Who { id: "cirno", name: "Cirno", classes: &["fairy", "ice_fairy", "youkai"], faith: "" },
    Who { id: "hong_meiling", name: "Hong_Meiling", classes: &["youkai"], faith: "" },
    Who { id: "koakuma", name: "Koakuma", classes: &["youkai", "devil", "magician"], faith: "" },
    Who { id: "patchouli_knowledge", name: "Patchouli_Knowledge", classes: &["youkai", "magician"], faith: "" },
    Who { id: "izayoi_sakuya", name: "Izayoi_Sakuya", classes: &["human"], faith: "" },
    Who { id: "remilia_scarlet", name: "Remilia_Scarlet", classes: &["vampire", "youkai"], faith: "" },
    Who { id: "flandre_scarlet", name: "Flandre_Scarlet", classes: &["vampire", "youkai"], faith: "" },
    Who { id: "letty_whiterock", name: "Letty_Whiterock", classes: &["youkai", "yuki_onna"], faith: "" },
    Who { id: "chen", name: "Chen", classes: &["youkai", "nekomata", "shikigami"], faith: "" },
    Who { id: "konpaku_youmu", name: "Konpaku_Youmu", classes: &["half_phantom"], faith: "" },
    Who { id: "saigyouji_yuyuko", name: "Saigyouji_Yuyuko", classes: &["ghost"], faith: "" },
    Who { id: "yakumo_ran", name: "Yakumo_Ran", classes: &["shikigami", "youkai"], faith: "" },
    Who { id: "yakumo_yukari", name: "Yakumo_Yukari", classes: &["youkai"], faith: "" },
    Who { id: "wriggle_nightbug", name: "Wriggle_Nightbug", classes: &["youkai", "nightbug"], faith: "" },
    Who { id: "inaba_tewi", name: "Inaba_Tewi", classes: &["earth_rabbit", "youkai"], faith: "" },
    Who { id: "reisen_udongein_inaba", name: "Reisen_Udongein_Inaba", classes: &["earth_rabbit", "former_moon_rabbit"], faith: "" },
    Who { id: "yagokoro_eirin", name: "Yagokoro_Eirin", classes: &["hourai_immortal"], faith: "" },
    Who { id: "houraisan_kaguya", name: "Houraisan_Kaguya", classes: &["hourai_immortal"], faith: "" },
    Who { id: "fujiwara_no_mokou", name: "Fujiwara_no_Mokou", classes: &["hourai_immortal"], faith: "" },
    Who { id: "ibuki_suika", name: "Ibuki_Suika", classes: &["youkai", "oni"], faith: "" },
    Who { id: "shameimaru_aya", name: "Shameimaru_Aya", classes: &["youkai", "tengu", "crow_tengu"], faith: "" },
    Who { id: "kawashiro_nitori", name: "Kawashiro_Nitori", classes: &["youkai", "kappa"], faith: "" },
    Who { id: "inubashiri_momiji", name: "Inubashiri_Momiji", classes: &["youkai", "tengu", "wolf_tengu"], faith: "" },
    Who { id: "kochiya_sanae", name: "Kochiya_Sanae", classes: &["human", "living_god", "miko"], faith: "moriya" },
    Who { id: "moriya_suwako", name: "Moriya_Suwako", classes: &["god", "lake_mountain_god"], faith: "moriya" },
    Who { id: "nagae_iku", name: "Nagae_Iku", classes: &["youkai"], faith: "" },
    Who { id: "hinanawi_tenshi", name: "Hinanawi_Tenshi", classes: &["celestial"], faith: "" },
    Who { id: "komeiji_satori", name: "Komeiji_Satori", classes: &["satori", "youkai"], faith: "" },
    Who { id: "komeiji_koishi", name: "Komeiji_Koishi", classes: &["satori", "youkai"], faith: "" },
    Who { id: "miyako_yoshika", name: "Miyako_Yoshika", classes: &["youkai", "jiangshi"], faith: "Taoist" },
    Who { id: "kaku_seiga", name: "Kaku_Seiga", classes: &["youkai", "hermit"], faith: "Taoist" },
    Who { id: "ibaraki_kasen", name: "Ibaraki_Kasen", classes: &["youkai", "oni", "hermit"], faith: "" },
    Who { id: "tatara_kogasa", name: "Tatara_Kogasa", classes: &["youkai", "karakase_obake"], faith: "" },
    Who { id: "houjuu_nue", name: "Houjuu_Nue", classes: &["youkai"], faith: "" },
    Who { id: "minamitsu_murasa", name: "Minamitsu_Murasa", classes: &["ship_phantom", "youkai"], faith: "" },
    Who { id: "kijin_seija", name: "Kijin_Seija", classes: &["youkai", "amanojaku"], faith: "" },
    Who { id: "yorigami_shion", name: "Yorigami_Shion", classes: &["youkai", "poverty_god"], faith: "" },
    Who { id: "yorigami_joon", name: "Yorigami_Jo'on", classes: &["youkai", "pestilence_god"], faith: "" },
    Who { id: "clownpiece", name: "Clownpiece", classes: &["fairy", "lampad_fairy", "youkai"], faith: "" },
    Who { id: "junko", name: "Junko", classes: &["divine_spirit"], faith: "" },
    Who { id: "kudamaki_tsukasa", name: "Kudamaki_Tsukasa", classes: &["tube_fox", "youkai"], faith: "" },
    Who { id: "soga_no_tojiko", name: "", classes: &["ghost"], faith: "Taoist" },
    Who { id: "wakasagihime", name: "", classes: &["youkai"], faith: "" },
    Who { id: "kagiyama_hina", name: "", classes: &["god"], faith: "" },
    Who { id: "hoshiguma_yuugi", name: "", classes: &["youkai", "oni"], faith: "" },
    Who { id: "nazrin", name: "", classes: &["youkai"], faith: "" },
    Who { id: "reiuji_utsuho", name: "", classes: &["youkai"], faith: "" },
];

const CARDS: &[(&str, &str)] = &[
    ("adamant_helix", "hoshiguma_yuugi"),
    ("agunisyain", "patchouli_knowledge"),
    ("annihilating_roar", "hoshiguma_yuugi"),
    ("anomalies_strength_disorder_and_spirits", "hoshiguma_yuugi"),
    ("bad_fortune", "kagiyama_hina"),
    ("biorhythmofthe_misfortune_god", "kagiyama_hina"),
    ("broken_amulet", "kagiyama_hina"),
    ("broken_charmof_protection", "kagiyama_hina"),
    ("catadioptric", "flandre_scarlet"),
    ("curse_of_dreams_and_reality", "yakumo_yukari"),
    ("cursed_hina_dolls", "kagiyama_hina"),
    ("dark_sideofthe_moon", "rumia"),
    ("demarcation", "rumia"),
    ("diamond_blizzard", "cirno"),
    ("double_spark", "kirisame_marisa"),
    ("dreadful_raging_waves", "hoshiguma_yuugi"),
    ("eternal_meek", "izayoi_sakuya"),
    ("exiled_doll", "kagiyama_hina"),
    ("fafurotskies_no_kiseki", "kochiya_sanae"),
    ("feng_wing_ascension", "fujiwara_no_mokou"),
    ("fenghuang_egg", "chen"),
    ("final_spark", "kirisame_marisa"),
    ("frost_columns", "cirno"),
    ("frost_king", "cirno"),
    ("fujiyama_volcano", "fujiwara_no_mokou"),
    ("gagouji_cyclone", "soga_no_tojiko"),
    ("great_raging_wavesofthe_reversed_scale", "wakasagihime"),
    ("hailstorm", "cirno"),
    ("hells_artificial_sun", "reiuji_utsuho"),
    ("hells_wheelof_pain", "hoshiguma_yuugi"),
    ("hikouchuu_nest", "yakumo_yukari"),
    ("houka_kenran", "hong_meiling"),
    ("icicle_fall", "cirno"),
    ("junko_spell_card", "junko"),
    ("kachoufuugetu", "kazami_yuuka"),
    ("kappa_pororoca", "kawashiro_nitori"),
    ("kasho_no_eimin", "saigyouji_yuyuko"),
    ("kerochan_fuuu_ni_makezu", "moriya_suwako"),
    ("kitsune_tanuki_youkai_laser", "yakumo_ran"),
    ("knock_out_in_three_steps", "hoshiguma_yuugi"),
    ("kujizasi", "kochiya_sanae"),
    ("lingering_cold", "letty_whiterock"),
    ("little_bug_storm", "wriggle_nightbug"),
    ("lunatic_red_slap", "wakasagihime"),
    ("master_spark", "kirisame_marisa"),
    ("mesh_light_darkness", "yakumo_yukari"),
    ("meteonic_shower", "kirisame_marisa"),
    ("meteor_on_earth", "wriggle_nightbug"),
    ("midnight_bird", "rumia"),
    ("minus_k", "cirno"),
    ("miracle_fruit", "kochiya_sanae"),
    ("misfortunes_wheel", "kagiyama_hina"),
    ("mishagujisama", "moriya_suwako"),
    ("moonlight_ray", "rumia"),
    ("moses_miracle", "kochiya_sanae"),
    ("musou_fuuin", "hakurei_reimu"),
    ("nami_to_tubu_no_kyoukai", "yakumo_yukari"),
    ("night_bird", "rumia"),
    ("nijuu_kokushichou", "yakumo_yukari"),
    ("non_directional_laser", "kirisame_marisa"),
    ("old_lady_ohganes_fire", "kagiyama_hina"),
    ("pain_flow", "kagiyama_hina"),
    ("pendulum_guard", "nazrin"),
    ("perfect_freeze", "cirno"),
    ("purification_river_deposit", "kagiyama_hina"),
    ("red_magic", "remilia_scarlet"),
    ("saikou_ranbu", "hong_meiling"),
    ("satuzin_doll", "izayoi_sakuya"),
    ("scale_wave", "wakasagihime"),
    ("scarlet_shoot", "remilia_scarlet"),
    ("schoolof_fish", "wakasagihime"),
    ("seijyahitumetu", "saigyouji_yuyuko"),
    ("spear_the_gungnir", "remilia_scarlet"),
    ("starbow_break", "flandre_scarlet"),
    ("stardust_reverie", "kirisame_marisa"),
    ("stormon_mt_ooe", "hoshiguma_yuugi"),
    ("tail_fin_slap", "wakasagihime"),
    ("tidal_waveofthe_lake", "wakasagihime"),
    ("yasaka_no_kamikaze", "kochiya_sanae"),
    ("youryoku_spoiler", "kochiya_sanae"),
    ("zenzinrui_no_hisouten", "hinanawi_tenshi"),
];

/// What the card `item` (its id, limited or not) hits by, cast by the character of that `name`.
fn bonus_of(name: &str, item: &str) -> f32 {
    let card = item.rsplit(':').next().unwrap_or(item);
    let card = card.strip_suffix("_limited").unwrap_or(card);
    let card = card.strip_prefix("spell_card_").unwrap_or(card);
    let Some((_, owner)) = CARDS.iter().find(|(c, _)| *c == card) else { return 1.0 };
    let (Some(me), Some(her)) = (FOLK.iter().find(|w| !name.is_empty() && w.name == name), FOLK.iter().find(|w| w.id == *owner)) else {
        return 1.0;
    };
    if me.id == her.id {
        OWN
    } else if me.classes.iter().any(|c| her.classes.contains(c)) || !me.faith.is_empty() && me.faith == her.faith {
        SHARED
    } else {
        1.0
    }
}

/// What the card `item` hits by, cast by the player with entity id `me`.
pub fn bonus(host: &dyn ServerHost, me: u32, item: &str) -> f32 {
    let tags = host.entity(me).and_then(|e| e.tags(host)).unwrap_or_default();
    tags.iter().find_map(|t| t.strip_prefix(CHARACTER_TAG)).map_or(1.0, |name| bonus_of(name, item))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_has_someone() {
        for g in crate::gen_info::GEN {
            assert!(CARDS.iter().any(|(c, _)| Some(*c) == g.item.strip_prefix("spell_card_")), "{}", g.item);
        }
        for (card, owner) in CARDS {
            assert!(FOLK.iter().any(|w| w.id == *owner), "{card}");
        }
    }

    #[test]
    fn her_own_card_hits_hardest() {
        let spark = "thkaguyamod:spell_card_master_spark";
        assert_eq!(bonus_of("Kirisame_Marisa", spark), OWN);
        assert_eq!(bonus_of("Kirisame_Marisa", "thkaguyamod:spell_card_master_spark_limited"), OWN);
        // Both are human; Alice and Marisa are both magicians.
        assert_eq!(bonus_of("Izayoi_Sakuya", spark), SHARED);
        assert_eq!(bonus_of("Alice_Margatroid", spark), SHARED);
        assert_eq!(bonus_of("Saigyouji_Yuyuko", spark), 1.0);
        // Seiga and Tojiko share only a faith.
        assert_eq!(bonus_of("Kaku_Seiga", "thkaguyamod:spell_card_gagouji_cyclone"), SHARED);
        assert_eq!(bonus_of("", spark), 1.0);
        assert_eq!(bonus_of("Kirisame_Marisa", "lunatic:roukanken"), 1.0);
    }
}
