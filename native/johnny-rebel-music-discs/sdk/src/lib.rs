#[derive(Default)]
struct JohnnyRebelMusicDiscs;

#[mod_api::horizon_mod]
impl mod_api::Hooks for JohnnyRebelMusicDiscs {
    fn loot_table_load(
        &self,
        _: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::LootTableLoadEvent<'_>,
    ) {
        loot::add_music_discs(event.table);
    }
}

mod loot;

// Horizon 26.3 omits custom songs from the synced registry. Use negative IDs
// for this mod's tracks so ordinary registry IDs remain unambiguous.
const DISC_EVENT_IDS: [(i32, &str); 5] = [
    (-0x4a52_0001, "johnny_rebel_music_discs:affirmative_action"),
    (-0x4a52_0002, "johnny_rebel_music_discs:reparations"),
    (-0x4a52_0003, "johnny_rebel_music_discs:jesse_showed_up"),
    (
        -0x4a52_0004,
        "johnny_rebel_music_discs:send_em_all_back_to_africa",
    ),
    (-0x4a52_0005, "johnny_rebel_music_discs:coon_town"),
];

pub fn encode_song(song: &str) -> Option<i32> {
    DISC_EVENT_IDS
        .iter()
        .find_map(|&(id, name)| (name == song).then_some(id))
}

pub fn decode_song(event: i32) -> Option<&'static str> {
    DISC_EVENT_IDS
        .iter()
        .find_map(|&(id, name)| (id == event).then_some(name))
}
