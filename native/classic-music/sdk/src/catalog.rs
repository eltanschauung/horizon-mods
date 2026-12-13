// Soundtrack order, followed by the standalone Boss track and aquatic singles.
pub struct Track {
    pub default_enabled: bool,
    pub key: &'static str,
    pub group: &'static str,
    pub event: &'static str,
    pub file: &'static str,
}
// Append " (Main Menu)" to the localized setting title for every classic_music:music.menu track.
pub const TRACKS: &[Track] = &[
    Track {
        default_enabled: true,
        key: "key",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/key",
    },
    Track {
        default_enabled: true,
        key: "subwoofer_lullaby",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/subwoofer_lullaby",
    },
    Track {
        default_enabled: true,
        key: "living_mice",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/living_mice",
    },
    Track {
        default_enabled: true,
        key: "haggstrom",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/haggstrom",
    },
    Track {
        default_enabled: true,
        key: "minecraft",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/minecraft",
    },
    Track {
        default_enabled: true,
        key: "oxygene",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/oxygene",
    },
    Track {
        default_enabled: true,
        key: "mice_on_venus",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/mice_on_venus",
    },
    Track {
        default_enabled: true,
        key: "dry_hands",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/dry_hands",
    },
    Track {
        default_enabled: true,
        key: "wet_hands",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/wet_hands",
    },
    Track {
        default_enabled: true,
        key: "clark",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/clark",
    },
    Track {
        default_enabled: true,
        key: "sweden",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/sweden",
    },
    Track {
        default_enabled: true,
        key: "danny",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/danny",
    },
    Track {
        default_enabled: true,
        key: "alpha",
        group: "classic_music.2013",
        event: "classic_music:music.credits",
        file: "minecraft:music/game/end/alpha",
    },
    Track {
        default_enabled: true,
        key: "dead_voxel",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/dead_voxel",
    },
    Track {
        default_enabled: true,
        key: "blind_spots",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/blind_spots",
    },
    Track {
        default_enabled: true,
        key: "moog_city_2",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/moog_city_2",
    },
    Track {
        default_enabled: true,
        key: "concrete_halls",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/concrete_halls",
    },
    Track {
        default_enabled: true,
        key: "biome_fest",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/biome_fest",
    },
    Track {
        default_enabled: true,
        key: "mutation",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/mutation",
    },
    Track {
        default_enabled: true,
        key: "haunt_muskie",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/haunt_muskie",
    },
    Track {
        default_enabled: true,
        key: "warmth",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/warmth",
    },
    Track {
        default_enabled: true,
        key: "floating_trees",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/floating_trees",
    },
    Track {
        default_enabled: true,
        key: "aria_math",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/aria_math",
    },
    Track {
        default_enabled: true,
        key: "ballad_of_the_cats",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/ballad_of_the_cats",
    },
    Track {
        default_enabled: true,
        key: "taswell",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/taswell",
    },
    Track {
        default_enabled: true,
        key: "beginning_2",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/beginning_2",
    },
    Track {
        default_enabled: true,
        key: "dreiton",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/dreiton",
    },
    Track {
        default_enabled: true,
        key: "the_end",
        group: "classic_music.2013",
        event: "classic_music:music.end",
        file: "minecraft:music/game/end/the_end",
    },
    Track {
        default_enabled: true,
        key: "boss",
        group: "classic_music.2013",
        event: "classic_music:music.dragon",
        file: "minecraft:music/game/end/boss",
    },
    Track {
        default_enabled: true,
        key: "dragon_fish",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/dragon_fish",
    },
    Track {
        default_enabled: true,
        key: "shuniji",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/shuniji",
    },
    Track {
        default_enabled: true,
        key: "axolotl",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/axolotl",
    },
    Track {
        default_enabled: false,
        key: "rubedo",
        group: "classic_music.2020",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/nether_wastes/rubedo",
    },
    Track {
        default_enabled: false,
        key: "chrysopoeia",
        group: "classic_music.2020",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/crimson_forest/chrysopoeia",
    },
    Track {
        default_enabled: false,
        key: "so_below",
        group: "classic_music.2020",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/soulsand_valley/so_below",
    },
    Track {
        default_enabled: false,
        key: "stand_tall",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/stand_tall",
    },
    Track {
        default_enabled: false,
        key: "left_to_bloom",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/left_to_bloom",
    },
    Track {
        default_enabled: false,
        key: "one_more_day",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/one_more_day",
    },
    Track {
        default_enabled: false,
        key: "wending",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/wending",
    },
    Track {
        default_enabled: false,
        key: "infinite_amethyst",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/infinite_amethyst",
    },
    Track {
        default_enabled: false,
        key: "an_ordinary_day",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/an_ordinary_day",
    },
    Track {
        default_enabled: false,
        key: "floating_dream",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/floating_dream",
    },
    Track {
        default_enabled: false,
        key: "comforting_memories",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/comforting_memories",
    },
    Track {
        default_enabled: false,
        key: "ancestry",
        group: "classic_music.2021",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/ancestry",
    },
    Track {
        default_enabled: false,
        key: "firebugs",
        group: "classic_music.2022",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/swamp/firebugs",
    },
    Track {
        default_enabled: false,
        key: "aerie",
        group: "classic_music.2022",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/swamp/aerie",
    },
    Track {
        default_enabled: false,
        key: "labyrinthine",
        group: "classic_music.2022",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/swamp/labyrinthine",
    },
    Track {
        default_enabled: false,
        key: "a_familiar_room",
        group: "classic_music.2023",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/a_familiar_room",
    },
    Track {
        default_enabled: false,
        key: "bromeliad",
        group: "classic_music.2023",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/bromeliad",
    },
    Track {
        default_enabled: false,
        key: "crescent_dunes",
        group: "classic_music.2023",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/crescent_dunes",
    },
    Track {
        default_enabled: false,
        key: "echo_in_the_wind",
        group: "classic_music.2023",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/echo_in_the_wind",
    },
    Track {
        default_enabled: false,
        key: "featherfall",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/featherfall",
    },
    Track {
        default_enabled: false,
        key: "watcher",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/watcher",
    },
    Track {
        default_enabled: false,
        key: "puzzlebox",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/puzzlebox",
    },
    Track {
        default_enabled: false,
        key: "komorebi",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/komorebi",
    },
    Track {
        default_enabled: false,
        key: "pokopoko",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/pokopoko",
    },
    Track {
        default_enabled: false,
        key: "yakusoku",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/yakusoku",
    },
    Track {
        default_enabled: false,
        key: "deeper",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/deeper",
    },
    Track {
        default_enabled: false,
        key: "eld_unknown",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/eld_unknown",
    },
    Track {
        default_enabled: false,
        key: "endless",
        group: "classic_music.2024",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/endless",
    },
    Track {
        default_enabled: false,
        key: "lilypad",
        group: "classic_music.2025",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/lilypad",
    },
    Track {
        default_enabled: false,
        key: "below_and_above",
        group: "classic_music.2025",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/below_and_above",
    },
    Track {
        default_enabled: false,
        key: "os_piano",
        group: "classic_music.2025",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/os_piano",
    },
    Track {
        default_enabled: false,
        key: "broken_clocks",
        group: "classic_music.2025",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/broken_clocks",
    },
    Track {
        default_enabled: false,
        key: "fireflies",
        group: "classic_music.2025",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/fireflies",
    },
    Track {
        default_enabled: false,
        key: "memories",
        group: "classic_music.2026",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/memories",
    },
    Track {
        default_enabled: false,
        key: "ebb",
        group: "classic_music.2026",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/ebb",
    },
    Track {
        default_enabled: false,
        key: "home",
        group: "classic_music.2026",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/home",
    },
    Track {
        default_enabled: false,
        key: "shores",
        group: "classic_music.2026",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/shores",
    },
    Track {
        default_enabled: false,
        key: "nightly",
        group: "classic_music.2026",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/nightly",
    },
];

// Start each release on a new page. Keep a song visible across GUI resizes.
pub fn pages(height: f32) -> impl Iterator<Item = std::ops::Range<usize>> {
    let capacity = (((height - 86.) / 24.).floor() as usize).max(1);
    let mut start = 0;
    std::iter::from_fn(move || {
        let group = TRACKS.get(start)?.group;
        let count = TRACKS[start..]
            .iter()
            .take(capacity)
            .take_while(|t| t.group == group)
            .count();
        start += count;
        Some(start - count..start)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_original_tracks_default_on() {
        assert_eq!(TRACKS.len(), 70);
        assert_eq!(TRACKS.iter().filter(|t| t.default_enabled).count(), 32);
        for t in TRACKS {
            assert_eq!(
                t.default_enabled,
                matches!(
                    t.group,
                    "classic_music.2011" | "classic_music.2013" | "classic_music.2018"
                )
            );
        }
    }
    #[test]
    fn each_song_once_in_release_order() {
        for height in [180., 240., 360., 480., 1080.] {
            let mut next = 0;
            for range in pages(height) {
                assert_eq!(range.start, next);
                assert!(
                    TRACKS[range.clone()]
                        .iter()
                        .all(|t| t.group == TRACKS[next].group)
                );
                assert!(range.len() as f32 * 24. + 86. <= height);
                next = range.end;
            }
            assert_eq!(next, TRACKS.len());
        }
    }
}
