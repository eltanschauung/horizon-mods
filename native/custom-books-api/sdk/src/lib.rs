use mod_api::{
    ClientHost, ClientLevelLoadEvent, Hooks, Registrar, RegistrationContext, SettingChangedEvent,
    SettingSpec,
};
use std::sync::atomic::{AtomicBool, Ordering};

const SETTING: &str = "disable_recipe_book";
static DISABLED: AtomicBool = AtomicBool::new(true);

pub fn disable_recipe_book() -> bool {
    DISABLED.load(Ordering::Relaxed)
}

fn refresh(host: &dyn ClientHost) {
    DISABLED.store(
        host.setting_bool(SETTING).unwrap_or(true),
        Ordering::Relaxed,
    );
}

#[derive(Default)]
struct CustomBooksApi;

#[mod_api::horizon_mod]
impl Hooks for CustomBooksApi {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        registrar
            .register_setting(SettingSpec::toggle(
                SETTING,
                "custom_books_api.setting.disable_recipe_book",
                true,
            ))
            .expect("valid Custom Books API setting");
    }

    fn client_level_load(&self, host: &mut dyn ClientHost, _: &mut ClientLevelLoadEvent<'_>) {
        refresh(host);
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        refresh(host);
    }
}
