fn backpack_menu_screen(value: Option<mod_api::Screen>, menu: &str) -> Option<mod_api::Screen> {
    value.or_else(|| mod_horizon_backpacks::menu_screen(menu))
}
