#[derive(Default)]
struct JohnnyRebelMusicDiscs;

#[mod_api::horizon_mod]
impl mod_api::Hooks for JohnnyRebelMusicDiscs {
    fn loot_table_load(
        &self,
        _: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::LootTableLoadEvent<'_>,
    ) {
        if !fairy_table(event.id) {
            loot::add_music_discs(event.table);
        }
    }

    // Shared or nested tables can be used by more than one mob.
    fn loot_drops(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LootDropsEvent<'_>,
    ) {
        if event
            .context
            .entity
            .is_some_and(|(_, kind)| fairy_kind(kind))
            || fairy_table(event.context.table)
        {
            event.drops.retain(|stack| {
                !stack
                    .item()
                    .id(host)
                    .starts_with("johnny_rebel_music_discs:music_disc_")
            });
        }
    }
}

mod loot;

fn fairy_kind(kind: &str) -> bool {
    kind.strip_prefix("minecraft:")
        .unwrap_or(kind)
        .strip_prefix("thmobs:")
        .is_some_and(fairy_path)
}

fn fairy_table(id: &str) -> bool {
    id.strip_prefix("thmobs:entities/").is_some_and(fairy_path)
}

fn fairy_path(path: &str) -> bool {
    path == "fairy" || path.ends_with("_fairy")
}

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
