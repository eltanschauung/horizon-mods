// SPDX-License-Identifier: MIT
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, Registrar, RegistrationContext, RenderHandEvent,
    SettingChangedEvent, SettingSpec,
};
use std::cell::Cell;

pub mod view_policy;

pub const ID: &str = "firstpersonmodel_horizon";

thread_local! {
    static SETTINGS: Cell<(bool, bool, bool)> = const { Cell::new((true, true, true)) };
    static BODY: Cell<(bool, bool)> = const { Cell::new((false, true)) };
}

pub fn settings() -> (bool, bool, bool) {
    SETTINGS.with(Cell::get)
}

pub fn prepare_frame(active: bool, vanilla: bool) {
    BODY.set((active, vanilla));
}

fn refresh(host: &dyn ClientHost) {
    SETTINGS.with(|state| {
        state.set((
            host.setting_bool("enabled").unwrap_or(true),
            host.setting_bool("auto_hide_body").unwrap_or(true),
            host.setting_bool("vanilla_hands").unwrap_or(true),
        ));
    });
}

#[derive(Default)]
struct FirstPersonModel;

#[mod_api::horizon_mod]
impl Hooks for FirstPersonModel {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = registrar.register_setting(SettingSpec::toggle(
            "enabled",
            "firstpersonmodel_horizon.enabled",
            true,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "vanilla_hands",
            "firstpersonmodel_horizon.vanilla_hands",
            true,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "auto_hide_body",
            "firstpersonmodel_horizon.auto_hide_body",
            true,
        ));
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        refresh(host);
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        refresh(host);
    }

    fn render_first_person_body(&self, _: &dyn ClientHost, event: &mut mod_api::RenderFirstPersonBodyEvent<'_>) {
        use mod_api::{FirstPersonBodyLayer as Layer, HumanoidPart};
        let (true, vanilla) = BODY.get() else { return };
        let Some(living) = &event.player.living else { return };
        let yaw = living.body_rot.to_radians();
        let distance = if living.pose == mod_api::Pose::Crouching { 0.35 } else { 0.25 } * living.scale;
        event.body.show = true;
        event.body.offset = [distance * yaw.sin(), 0.0, -distance * yaw.cos()];
        event.body.hidden.hide(HumanoidPart::Head);
        event.body.hidden.hide(HumanoidPart::Hat);
        for layer in [Layer::Helmet, Layer::HeadItem, Layer::Ears] {
            event.body.hide_layer(layer);
        }
        if vanilla {
            event.body.hide_layer(Layer::HeldItems);
        }
    }

    fn render_hand(&self, _: &dyn ClientHost, _: &mut RenderHandEvent<'_, '_>) -> Flow {
        if BODY.get() == (true, false) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}
