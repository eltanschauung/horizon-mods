// Soundtrack order, followed by the standalone Boss track and aquatic singles.
pub struct Track {
    pub key: &'static str,
    pub group: &'static str,
    pub event: &'static str,
    pub file: &'static str,
}
pub const TRACKS: &[Track] = &[
    Track {
        key: "key",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/key",
    },
    Track {
        key: "subwoofer_lullaby",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/subwoofer_lullaby",
    },
    Track {
        key: "living_mice",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/living_mice",
    },
    Track {
        key: "haggstrom",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/haggstrom",
    },
    Track {
        key: "minecraft",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/minecraft",
    },
    Track {
        key: "oxygene",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/oxygene",
    },
    Track {
        key: "mice_on_venus",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/mice_on_venus",
    },
    Track {
        key: "dry_hands",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/dry_hands",
    },
    Track {
        key: "wet_hands",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/wet_hands",
    },
    Track {
        key: "clark",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/clark",
    },
    Track {
        key: "sweden",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/sweden",
    },
    Track {
        key: "danny",
        group: "classic_music.2011",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/danny",
    },
    Track {
        key: "alpha",
        group: "classic_music.2013",
        event: "classic_music:music.credits",
        file: "minecraft:music/game/end/alpha",
    },
    Track {
        key: "dead_voxel",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/dead_voxel",
    },
    Track {
        key: "blind_spots",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/blind_spots",
    },
    Track {
        key: "moog_city_2",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/moog_city_2",
    },
    Track {
        key: "concrete_halls",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/concrete_halls",
    },
    Track {
        key: "biome_fest",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/biome_fest",
    },
    Track {
        key: "mutation",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/mutation",
    },
    Track {
        key: "haunt_muskie",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/haunt_muskie",
    },
    Track {
        key: "warmth",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/warmth",
    },
    Track {
        key: "floating_trees",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/floating_trees",
    },
    Track {
        key: "aria_math",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/aria_math",
    },
    Track {
        key: "ballad_of_the_cats",
        group: "classic_music.2013",
        event: "classic_music:music.nether",
        file: "minecraft:music/game/nether/ballad_of_the_cats",
    },
    Track {
        key: "taswell",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/taswell",
    },
    Track {
        key: "beginning_2",
        group: "classic_music.2013",
        event: "classic_music:music.menu",
        file: "minecraft:music/menu/beginning_2",
    },
    Track {
        key: "dreiton",
        group: "classic_music.2013",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/creative/dreiton",
    },
    Track {
        key: "the_end",
        group: "classic_music.2013",
        event: "classic_music:music.end",
        file: "minecraft:music/game/end/the_end",
    },
    Track {
        key: "boss",
        group: "classic_music.2013",
        event: "classic_music:music.dragon",
        file: "minecraft:music/game/end/boss",
    },
    Track {
        key: "dragon_fish",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/dragon_fish",
    },
    Track {
        key: "shuniji",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/shuniji",
    },
    Track {
        key: "axolotl",
        group: "classic_music.2018",
        event: "classic_music:music.overworld",
        file: "minecraft:music/game/water/axolotl",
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
            assert_eq!(next, 32);
        }
    }
}
