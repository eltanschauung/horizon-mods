pub const ID: &str = "minimap";
pub const TOGGLE_WAYPOINTS_KEY: &str = "toggle_waypoints_key";
pub const SHOW_WAYPOINTS: &str = "show_waypoints";
pub const NAME: &str = "Minimap";
pub const VERSION: &str = "2.2.8";
pub const DESCRIPTION: &str = "A map of the terrain around you in a corner, in map colours, square or round, north up or turning with you. Horizon's own.";
/// The corners, as the settings files name them and the page labels them.
pub const CORNERS: [(&str, &str); 4] = [
    ("top_left", "Top left"),
    ("top_right", "Top right"),
    ("bottom_left", "Bottom left"),
    ("bottom_right", "Bottom right"),
];
/// Sides in GUI pixels, and blocks per map pixel.
pub const SIZES: [(u8, &str); 3] = [(64, "Small"), (96, "Medium"), (128, "Large")];
pub const ZOOMS: [f32; 4] = [0.5, 1.0, 2.0, 4.0];
/// The "Icon Size" steps for mob heads and dots.
pub const ICON_SCALES: [f32; 5] = [0.5, 0.75, 1.0, 1.25, 1.5];

/// The settings, as the WebAssembly Minimap kept them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Indices in `CORNERS`, `SIZES` and `ZOOMS`.
    pub corner: usize,
    pub size: usize,
    pub round: bool,
    pub zoom: usize,
    pub rotate: bool,
    pub show_coordinates: bool,
    pub show_waypoints: bool,
    pub outline: usize,
    pub player_head: bool,
    pub show_biome: bool,
    pub show_dimension: bool,
    pub show_time: bool,
    pub show_day: bool,
    pub show_light: bool,
    pub show_facing: bool,
    pub show_hostile: bool,
    pub show_passive: bool,
    pub show_players: bool,
    pub show_mob_names: bool,
    pub mob_heads: bool,
    /// Index in `ICON_SCALES`.
    pub icon_size: usize,
}

/// The info and mob toggles: (key, label, default).
pub const EXTRA_TOGGLES: [(&str, &str, bool); 11] = [
    ("show_biome", "minimap.show_biome", true),
    ("show_dimension", "minimap.show_dimension", false),
    ("show_time", "minimap.show_time", true),
    ("show_day", "minimap.show_day", true),
    ("show_light", "minimap.show_light", false),
    ("show_facing", "minimap.show_facing", false),
    ("show_hostile", "minimap.show_hostile", false),
    ("show_passive", "minimap.show_passive", false),
    ("show_players", "minimap.show_players", true),
    ("mob_heads", "minimap.mob_heads", true),
    ("show_mob_names", "minimap.show_mob_names", false),
];

impl Settings {
    /// From the stored values; the extra's defaults (top right, medium,
    /// square, 1 block per pixel, north up) for the ones missing.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Self {
        let get = |key: &str| get(key).map(|v| v.trim().to_owned());
        let find = |key: &str, values: &[String], default: usize| {
            if let Some(index) = get(&format!("{key}_choice"))
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|&index| index < values.len())
            {
                return index;
            }
            get(key)
                .and_then(|v| values.iter().position(|s| *s == v))
                .unwrap_or(default)
        };
        let flag = |key: &str| {
            let default = EXTRA_TOGGLES.iter().find(|t| t.0 == key).is_some_and(|t| t.2);
            get(key).map_or(default, |v| v == "true")
        };
        let corners: Vec<String> = CORNERS.iter().map(|c| c.0.to_owned()).collect();
        let sizes: Vec<String> = SIZES.iter().map(|s| s.0.to_string()).collect();
        let zooms: Vec<String> = ZOOMS.iter().map(f32::to_string).collect();
        Self {
            corner: find("corner", &corners, 1),
            size: find("size", &sizes, 0),
            round: find("shape", &["square".into(), "round".into()], 0) == 1,
            zoom: find("zoom", &zooms, 1),
            rotate: get("rotate").as_deref() == Some("true"),
            show_coordinates: get("show_coordinates").as_deref().unwrap_or("true") == "true",
            show_waypoints: get(SHOW_WAYPOINTS).as_deref() != Some("false"),
            player_head: get("player_head").as_deref() == Some("true"),
            show_biome: flag("show_biome"),
            show_dimension: flag("show_dimension"),
            show_time: flag("show_time"),
            show_day: flag("show_day"),
            show_light: flag("show_light"),
            show_facing: flag("show_facing"),
            show_hostile: flag("show_hostile"),
            show_passive: flag("show_passive"),
            show_players: flag("show_players"),
            show_mob_names: flag("show_mob_names"),
            mob_heads: flag("mob_heads"),
            icon_size: get("icon_size_choice")
                .and_then(|v| v.parse().ok())
                .filter(|i: &usize| *i < ICON_SCALES.len())
                .unwrap_or(2),
            outline: find(
                "outline",
                &["black".into(), "stone".into(), "bamboo".into()],
                1,
            ),
        }
    }
    /// How much to scale mob heads and dots.
    pub fn icon_scale(&self) -> f32 {
        ICON_SCALES[self.icon_size]
    }
    /// What Horizon's minimap draws: (side, blocks per pixel).
    pub fn view(&self) -> (f32, f32) {
        (f32::from(SIZES[self.size].0), ZOOMS[self.zoom])
    }
}

thread_local! {
    /// The settings, read once from the files, then kept.
    static SETTINGS: std::cell::Cell<Option<Settings>> = const { std::cell::Cell::new(None) };
}

/// The settings, read once through `get` (one file per key).
pub fn settings(get: impl Fn(&str) -> Option<String>) -> Settings {
    SETTINGS.with(|s| {
        let found = s.get().unwrap_or_else(|| Settings::read(get));
        s.set(Some(found));
        found
    })
}

/// Replaces the settings (the settings page changed them).
pub fn clear_settings() {
    SETTINGS.with(|s| s.set(None));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_options_keep_the_fork_defaults() {
        let settings = Settings::read(|_| None);
        assert_eq!((settings.corner, settings.size, settings.zoom), (1, 0, 1));
        assert!(!settings.round && !settings.rotate && !settings.player_head);
        assert!(settings.show_coordinates && settings.show_waypoints);
        assert_eq!(settings.outline, 1);
        assert!(settings.show_biome && settings.show_time && settings.show_day && settings.show_players && settings.mob_heads);
        assert!(!settings.show_hostile && !settings.show_passive, "mobs are off until switched on");
        assert_eq!(settings.icon_scale(), 1.0);
        assert!(!settings.show_mob_names);
        assert!(!settings.show_dimension && !settings.show_light && !settings.show_facing && !settings.show_passive);
    }

    #[test]
    fn info_toggles_read_their_files() {
        let settings = Settings::read(|key| match key {
            "show_biome" => Some("false".to_owned()),
            "show_light" => Some("true".to_owned()),
            _ => None,
        });
        assert!(!settings.show_biome && settings.show_light);
    }

    #[test]
    fn icon_size_reads_its_choice() {
        let small = Settings::read(|key| (key == "icon_size_choice").then(|| "0".to_owned()));
        assert_eq!(small.icon_scale(), 0.5);
        let bad = Settings::read(|key| (key == "icon_size_choice").then(|| "9".to_owned()));
        assert_eq!(bad.icon_scale(), 1.0);
    }

    #[test]
    fn waypoint_visibility_restores_from_saved_settings() {
        for (value, expected) in [("false", false), ("true", true)] {
            let settings = Settings::read(|key| (key == SHOW_WAYPOINTS).then(|| value.to_owned()));
            assert_eq!(settings.show_waypoints, expected);
        }
    }

    #[test]
    fn legacy_files_keep_their_meanings() {
        let settings = Settings::read(|key| {
            match key {
                "corner" => Some("bottom_left"),
                "size" => Some("128\n"),
                "shape" => Some("round"),
                "zoom" => Some("1"),
                "rotate" => Some("true"),
                "show_coordinates" => Some("false"),
                "outline" => Some("bamboo"),
                "player_head" => Some("true"),
                _ => None,
            }
            .map(str::to_owned)
        });
        assert_eq!((settings.corner, settings.size, settings.zoom), (2, 2, 1));
        assert!(settings.round && settings.rotate && settings.player_head);
        assert!(!settings.show_coordinates);
        assert_eq!(settings.outline, 2);
    }

    #[test]
    fn stored_sdk_choices_override_legacy_values() {
        let settings = Settings::read(|key| {
            match key {
                "corner" => Some("bottom_left"),
                "corner_choice" => Some("0"),
                "size" => Some("128"),
                "size_choice" => Some("9"),
                "zoom" => Some("1"),
                "zoom_choice" => Some("2"),
                _ => None,
            }
            .map(str::to_owned)
        });
        assert_eq!((settings.corner, settings.size, settings.zoom), (0, 2, 2));
    }
}
