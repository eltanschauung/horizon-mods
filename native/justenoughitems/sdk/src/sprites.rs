// The GUI textures the mod draws: JEI's (https://github.com/mezz/JustEnoughItems,
// branch 26.3) and MezzConfig GUI's (https://github.com/mezz/MezzConfigGui, branch
// 26.3), both MIT, in assets/justenoughitems/textures/gui/sprites/. Made by tools/sprites.mjs;
// don't edit by hand.

/// A sprite of the game's GUI atlas.
pub struct Sprite {
    pub name: &'static str,
    pub width: u16,
    pub height: u16,
    /// Nine-slice borders (left, top, right, bottom) where it stretches.
    pub border: Option<[u16; 4]>,
}

/// gui_background_v2.png, 64x64, nine-slice 16 16 16 16.
pub const GUI_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/gui_background_v2", width: 64, height: 64, border: Some([16, 16, 16, 16]) };

/// single_recipe_background_v2.png, 64x64, nine-slice 16 16 16 16.
pub const RECIPE_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/single_recipe_background_v2", width: 64, height: 64, border: Some([16, 16, 16, 16]) };

/// catalyst_tab_v2.png, 28x28, nine-slice 8 8 9 8.
pub const CATALYST_TAB: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/catalyst_tab_v2", width: 28, height: 28, border: Some([8, 8, 9, 8]) };

/// recipe_catalyst_slot_background_v2.png, 18x18, nine-slice 4 4 4 4.
pub const CATALYST_SLOT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/recipe_catalyst_slot_background_v2", width: 18, height: 18, border: Some([4, 4, 4, 4]) };

/// tab_selected.png, 24x24.
pub const TAB_SELECTED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/tab_selected", width: 24, height: 24, border: None };

/// tab_unselected.png, 24x24.
pub const TAB_UNSELECTED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/tab_unselected", width: 24, height: 24, border: None };

/// slot.png, 18x18.
pub const SLOT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/slot", width: 18, height: 18, border: None };

/// output_slot.png, 26x26.
pub const OUTPUT_SLOT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/output_slot", width: 26, height: 26, border: None };

/// recipe_arrow.png, 22x16.
pub const RECIPE_ARROW: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/recipe_arrow", width: 22, height: 16, border: None };

/// recipe_arrow_filled.png, 22x16.
pub const RECIPE_ARROW_FILLED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/recipe_arrow_filled", width: 22, height: 16, border: None };

/// recipe_plus_sign.png, 13x13.
pub const RECIPE_PLUS: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/recipe_plus_sign", width: 13, height: 13, border: None };

/// button_disabled_v2.png, 20x20, nine-slice 6 6 6 6.
pub const BUTTON_DISABLED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/button_disabled_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_enabled_v2.png, 20x20, nine-slice 6 6 6 6.
pub const BUTTON_ENABLED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/button_enabled_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_highlight_v2.png, 20x20, nine-slice 6 6 6 6.
pub const BUTTON_HIGHLIGHT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/button_highlight_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_pressed_v2.png, 20x20, nine-slice 6 6 6 6.
pub const BUTTON_PRESSED: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/button_pressed_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_pressed_highlight_v2.png, 20x20, nine-slice 6 6 6 6.
pub const BUTTON_PRESSED_HIGHLIGHT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/button_pressed_highlight_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// search_background_v2.png, 20x20, nine-slice 6 6 6 6.
pub const SEARCH_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/search_background_v2", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// brewing_stand_background_v2.png, 64x60.
pub const BREWING_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/brewing_stand_background_v2", width: 64, height: 60, border: None };

/// brewing_stand_arrow.png, 7x27.
pub const BREWING_ARROW: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/brewing_stand_arrow", width: 7, height: 27, border: None };

/// brewing_stand_bubbles.png, 11x28.
pub const BREWING_BUBBLES: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/brewing_stand_bubbles", width: 11, height: 28, border: None };

/// brewing_stand_blaze_heat.png, 18x4.
pub const BREWING_HEAT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/brewing_stand_blaze_heat", width: 18, height: 4, border: None };

/// icons/arrow_next_v2.png, 9x7.
pub const ICON_ARROW_NEXT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/arrow_next_v2", width: 9, height: 7, border: None };

/// icons/arrow_previous_v2.png, 9x7.
pub const ICON_ARROW_PREVIOUS: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/arrow_previous_v2", width: 9, height: 7, border: None };

/// icons/shapeless_icon_v2.png, 32x32.
pub const ICON_SHAPELESS: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/shapeless_icon_v2", width: 32, height: 32, border: None };

/// icons/recipe_transfer.png, 7x7.
pub const ICON_TRANSFER: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/recipe_transfer", width: 7, height: 7, border: None };

/// icons/config_button.png, 16x16.
pub const ICON_CONFIG: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/config_button", width: 16, height: 16, border: None };

/// icons/config_button_cheat.png, 16x16.
pub const ICON_CONFIG_CHEAT: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/config_button_cheat", width: 16, height: 16, border: None };

/// icons/bookmark_button_enabled.png, 16x16.
pub const ICON_BOOKMARK_ON: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/bookmark_button_enabled", width: 16, height: 16, border: None };

/// icons/bookmark_button_disabled.png, 16x16.
pub const ICON_BOOKMARK_OFF: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/bookmark_button_disabled", width: 16, height: 16, border: None };

/// icons/flame.png, 14x14.
pub const ICON_FLAME: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/flame", width: 14, height: 14, border: None };

/// icons/flame_empty.png, 14x14.
pub const ICON_FLAME_EMPTY: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/flame_empty", width: 14, height: 14, border: None };

/// icons/list_badge.png, 9x9.
pub const ICON_LIST: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/list_badge", width: 9, height: 9, border: None };

/// icons/tag_badge.png, 9x9.
pub const ICON_TAG: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/icons/tag_badge", width: 9, height: 9, border: None };

/// gui_background.png, 64x64, nine-slice 16 16 16 16.
pub const CONFIG_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/gui_background", width: 64, height: 64, border: Some([16, 16, 16, 16]) };

/// button_disabled.png, 20x20, nine-slice 6 6 6 6.
pub const CONFIG_BUTTON_DISABLED: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/button_disabled", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_enabled.png, 20x20, nine-slice 6 6 6 6.
pub const CONFIG_BUTTON_ENABLED: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/button_enabled", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// button_highlight.png, 20x20, nine-slice 6 6 6 6.
pub const CONFIG_BUTTON_HIGHLIGHT: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/button_highlight", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// search_background.png, 20x20, nine-slice 6 6 6 6.
pub const CONFIG_SEARCH_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/search_background", width: 20, height: 20, border: Some([6, 6, 6, 6]) };

/// scrollbar_background.png, 14x50, nine-slice 6 6 6 6.
pub const CONFIG_SCROLLBAR_BACKGROUND: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/scrollbar_background", width: 14, height: 50, border: Some([6, 6, 6, 6]) };

/// scrollbar_marker.png, 12x15, nine-slice 2 2 2 1.
pub const CONFIG_SCROLLBAR_MARKER: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/scrollbar_marker", width: 12, height: 15, border: Some([2, 2, 2, 1]) };

/// mod_tab_selected.png, 24x24, nine-slice 4 4 4 4.
pub const CONFIG_MOD_TAB_SELECTED: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/mod_tab_selected", width: 24, height: 24, border: Some([4, 4, 4, 4]) };

/// checkbox.png, 18x18.
pub const CONFIG_CHECKBOX: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/checkbox", width: 18, height: 18, border: None };

/// checkbox_highlight.png, 18x18.
pub const CONFIG_CHECKBOX_HIGHLIGHT: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/checkbox_highlight", width: 18, height: 18, border: None };

/// icons/check.png, 12x10.
pub const CONFIG_ICON_CHECK: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/icons/check", width: 12, height: 10, border: None };

/// icons/x.png, 10x10.
pub const CONFIG_ICON_X: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/icons/x", width: 10, height: 10, border: None };

/// icons/reset.png, 12x10.
pub const CONFIG_ICON_RESET: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/icons/reset", width: 12, height: 10, border: None };

/// icons/arrow_down.png, 9x9.
pub const CONFIG_ICON_ARROW_DOWN: Sprite = Sprite { name: "justenoughitems:gui/sprites/mezz_config/icons/arrow_down", width: 9, height: 9, border: None };

/// jei-icon.png, 32x32.
pub const JEI_ICON: Sprite = Sprite { name: "justenoughitems:gui/sprites/jei/jei_icon", width: 32, height: 32, border: None };
