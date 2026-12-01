// SPDX-License-Identifier: EUPL-1.2-or-later
fn visible_effects(
    mut panels: Vec<inventory_effects::EffectPanel<'_>>,
) -> Vec<inventory_effects::EffectPanel<'_>> {
    let Some(first) = panels.first() else {
        return panels;
    };
    let origin = first.y;
    let count = panels.len();
    panels.retain(|panel| {
        panel.effect.show_icon || panel.effect.id != mod_arcadiandream::HOURAI_EFFECT
    });
    if panels.len() != count {
        let spacing = if panels.len() > 5 {
            132 / (panels.len() as i32 - 1)
        } else {
            33
        };
        for (index, panel) in panels.iter_mut().enumerate() {
            panel.y = origin + index as i32 * spacing;
            panel.spacing = spacing;
        }
    }
    panels
}
