fn kappa_menu_screen(value: Option<mod_api::Screen>, menu: &str) -> Option<mod_api::Screen> {
    value.or_else(|| mod_kappa_tech::menu_screen(menu))
}
