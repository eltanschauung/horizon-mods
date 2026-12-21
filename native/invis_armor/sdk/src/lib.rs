// SPDX-License-Identifier: MIT
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};

use mod_api::{
    ClientHost, ClientTickPostEvent, Hooks, Registrar, RegistrationContext, SettingSpec,
};

const ID: &str = "invis_armor";
const PERCENT_MASK: u16 = 0x7f;
const DISABLED: u16 = u16::MAX;
static SETTINGS: AtomicU16 = AtomicU16::new(DISABLED);

struct Slot {
    setting: &'static str,
    label: &'static str,
    layer: &'static str,
    default_visible: bool,
}

const SLOTS: [Slot; 4] = [
    Slot {
        setting: "helmets",
        label: "invis_armor.helmets",
        layer: "helmet",
        default_visible: true,
    },
    Slot {
        setting: "chestplates",
        label: "invis_armor.chestplates",
        layer: "chestplate",
        default_visible: false,
    },
    Slot {
        setting: "leggings",
        label: "invis_armor.leggings",
        layer: "leggings",
        default_visible: false,
    },
    Slot {
        setting: "boots",
        label: "invis_armor.boots",
        layer: "boots",
        default_visible: false,
    },
];

fn visibility_bit(index: usize) -> u16 {
    1 << (7 + index)
}

#[derive(Default)]
struct InvisibleArmor;

#[mod_api::horizon_mod]
impl Hooks for InvisibleArmor {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = registrar.register_setting(SettingSpec::range(
            "opacity",
            "invis_armor.opacity",
            0.0,
            100.0,
            100.0,
            100.0,
        ));
        for slot in &SLOTS {
            let _ = registrar.register_setting(SettingSpec::toggle(
                slot.setting,
                slot.label,
                slot.default_visible,
            ));
        }
    }

    fn render_worn_equipment(&self, _: &dyn ClientHost, event: &mut mod_api::RenderWornEquipmentEvent<'_>) {
        use mod_api::{EquipmentRenderSlot as Slot, EquipmentRenderPart as Part};
        if event.entity.kind != "minecraft:player" {
            return;
        }
        // c666da0 exposes hide and RGB tint, but no fractional alpha.
        for (slot, layer) in [
            (Slot::Head, "helmet"), (Slot::Chest, "chestplate"), (Slot::Elytra, "chestplate"),
            (Slot::Legs, "leggings"), (Slot::Feet, "boots"),
        ] {
            if opacity(1.0, layer) == 0.0 {
                event.equipment.hide(slot, Part::Base);
            }
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if !host.on(ID) {
            SETTINGS.store(DISABLED, Relaxed);
            return;
        }

        // One atomic snapshot gives the render hook the opacity and all four slots.
        let mut settings = host
            .setting_f64("opacity")
            .unwrap_or(100.0)
            .clamp(0.0, 100.0) as u16;
        for (index, slot) in SLOTS.iter().enumerate() {
            if host
                .setting_bool(slot.setting)
                .unwrap_or(slot.default_visible)
            {
                settings |= visibility_bit(index);
            }
        }
        SETTINGS.store(settings, Relaxed);
    }
}

pub fn opacity(original: f32, layer: &str) -> f32 {
    let settings = SETTINGS.load(Relaxed);
    if settings == DISABLED {
        return original;
    }
    let Some(index) = SLOTS.iter().position(|slot| slot.layer == layer) else {
        return original;
    };
    if settings & visibility_bit(index) == 0 {
        return 0.0;
    }
    f32::from(settings & PERCENT_MASK) / 100.0
}
