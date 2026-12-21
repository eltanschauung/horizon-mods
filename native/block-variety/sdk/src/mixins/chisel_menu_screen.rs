fn chisel_menu_screen(value: Option<mod_api::Screen>, menu: &str) -> Option<mod_api::Screen> {
    value.or_else(|| mod_block_variety_native::menu_screen(menu))
}
