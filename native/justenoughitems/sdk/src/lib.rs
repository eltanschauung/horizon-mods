//! Just Enough Items for Horizon: a port of JEI (Just Enough Items) by mezz to Horizon's
//! mod API, as a native mod. JEI's own interface with JEI's sprites over the game's
//! container screens: the ingredient list and its search, the bookmarks, the recipes
//! screen with every vanilla category and every other mod's, "+" into the crafting
//! grid, cheat mode, and JEI's config screen (MezzConfig GUI's).
//!
//! - `runtime`: the search grammar, the lists, the recipe lookups, the settings and
//!   the labels, with no game types (`cargo test`).
//! - `data`: the game's items and recipes read into that model; `fallback` reads a
//!   recipe type no mod describes from its JSON; `api` keeps what other mods hand over.
//! - `ores`: where the ores generate, a category of JEI's own.
//! - `glue`: the state, the mouse and keys, and what changes the game.
//! - `view` and `gfx`: drawing. `sprites`: JEI's textures in the game's GUI atlas.
//! - `config` and `options`: JEI's config screen and where it opens.
//!
//! Other mods reach JEI through the functions below, under an optional dependency:
//!
//! ```toml
//! [dependencies]
//! justenoughitems = { version = "^1.2", optional = true }
//! ```
//!
//! ```rust,ignore
//! mod_api::if_installed!(host, justenoughitems, {
//!     justenoughitems::recipe_categories("mymod", &categories_json);
//! });
//! ```
pub mod api;
pub mod ores;
mod ores_table;
pub mod runtime;
pub mod stacks;

#[cfg(not(test))]
mod config;
#[cfg(not(test))]
mod data;
#[cfg(not(test))]
mod fallback;
#[cfg(not(test))]
mod gfx;
#[cfg(not(test))]
mod glue;
#[cfg(not(test))]
mod options;
#[cfg(not(test))]
mod sprites;
#[cfg(not(test))]
mod view;

/// Hands JEI a mod's recipe categories, replacing what it handed before (an empty
/// list takes them away): JSON in the "horizon recipe categories v1" schema `api`
/// describes, which REI and EMI for Horizon read too. JEI makes its tables again at
/// the next frame. Call it again whenever they change.
pub fn recipe_categories(mod_id: &str, categories: &mod_api::serde_json::Value) {
    api::set(mod_id, categories);
}

/// Asks JEI to show a stack's recipes (or, with `uses`, what it is used for), as
/// from a mod's own screen (a guide book): over the inventory, and the screen before
/// comes back when the recipes close. `item` is a `/give`-syntax stack
/// (`minecraft:potion[minecraft:potion_contents={potion:"minecraft:water"}]`).
/// Done at the next frame, when JEI has recipes for it.
pub fn show_recipes(item: &str, uses: bool) {
    let lookup = if uses { runtime::Lookup::Uses(0) } else { runtime::Lookup::Recipes(0) };
    api::ask(item, lookup);
}


#[cfg(not(test))]
pub use events::hooks;

/// The hooks the game calls; `#[mod_api::horizon_mod]` makes the `hooks` entry point the
/// launcher looks for at the crate root.
#[cfg(not(test))]
mod events {
    use super::{glue, options, runtime as jei, view};
    use crate::gfx::Gfx;
    use mod_api::*;

    #[derive(Default)]
    struct JustEnoughItems;

    fn flow(taken: bool) -> Flow {
        if taken { Flow::Cancel } else { Flow::Continue }
    }

    #[mod_api::horizon_mod]
    impl Hooks for JustEnoughItems {
        fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
            glue::keep_mod_names(cx.mods());
            for (key, default) in jei::Settings::TOGGLES {
                let _ = r.register_setting(
                    SettingSpec::toggle(*key, format!("justenoughitems.setting.{key}"), *default)
                        .tooltip(format!("justenoughitems.setting.{key}.tooltip")),
                );
            }
            let modes: Vec<String> = jei::Mode::ALL.iter().map(|m| format!("justenoughitems.mode.{}", m.name())).collect();
            for (key, default) in jei::Settings::MODES {
                let _ = r.register_setting(
                    SettingSpec::choice(*key, format!("justenoughitems.setting.{key}"), modes.clone(), default.index())
                        .tooltip(format!("justenoughitems.setting.{key}.tooltip")),
                );
            }
            // Options > Mods > Just Enough Items: a row that opens JEI's config screen
            // (both values "Open...", so each press is a change).
            let open = "justenoughitems.config_screen.open".to_owned();
            let _ = r.register_setting(
                SettingSpec::choice(options::SETTING, "justenoughitems.setting.config_screen", vec![open.clone(), open], 0)
                    .tooltip("justenoughitems.setting.config_screen.tooltip"),
            );
            for (name, _, key, ctrl) in jei::KEYS {
                let mut k = KeyRegistration::new(name, key)
                    .label(&format!("justenoughitems.key.{name}"))
                    .context(KeyConflictContext::Gui);
                if *ctrl {
                    k = k.modifiers(ClientModifiers::new(2));
                }
                r.register_key_mapping(k);
            }
        }

        // ---- the client --------------------------------------------------------------

        fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
            glue::frame(host);
            options::frame(host);
        }

        fn recipes_received(&self, _: &mut dyn ClientHost, event: &mut RecipesReceivedEvent<'_>) {
            glue::recipes_changed(event.recipe_types);
        }

        fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
            glue::forget();
            glue::recipes_changed(&[]);
        }

        fn setting_changed(&self, _: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
            if event.mod_id != jei::ID {
                return;
            }
            if event.key == options::SETTING {
                options::ask("options");
            }
            // A switch on the page: read the settings again.
            glue::with(|s| {
                s.settings = None;
                s.filtered = None;
            });
        }

        fn screen_render_pre(&self, _: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
            flow(options::hides(event.screen))
        }

        fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
            if !glue::screen_shown(host, event.screen) {
                return;
            }
            let screen = event.screen;
            let mut g = Gfx::new(&mut *event.draw, host, screen.mouse);
            glue::with(|s| {
                glue::observe(host, screen, s);
                glue::settings(host, s);
                s.shown = true;
                view::draw(&mut g, s);
            });
        }

        fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
            let screen = event.screen;
            let mut g = Gfx::new(&mut *event.draw, host, screen.mouse);
            if options::is_open() {
                options::render(&mut g, screen);
                return;
            }
            if glue::screen_shown(host, screen) {
                glue::with(|s| view::tooltip(&mut g, s));
            }
        }

        fn render_tooltip_pre(&self, _: &dyn ClientHost, _: &mut RenderTooltipPreEvent<'_>) -> Flow {
            flow(glue::hide_tooltip())
        }

        fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
            flow(options::pressed(host, event.screen, event.button, event.modifiers) || glue::pressed(host, event.screen, event.button, event.modifiers))
        }

        fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
            flow(options::released(host, event.screen, event.button) || glue::released(host, event.screen, event.button))
        }

        fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
            flow(options::dragged(host, event.screen, event.button) || glue::dragged(host, event.screen, event.button))
        }

        fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
            flow(options::scrolled(host, event.screen, event.scroll) || glue::scrolled(host, event.screen, event.scroll))
        }

        fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
            flow(options::key_pressed(host, event.screen, event.key, event.modifiers) || glue::key_pressed(host, event.screen, event.key, event.modifiers))
        }

        fn screen_key_released_pre(&self, _: &dyn ClientHost, event: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
            flow(options::key_released(event.screen))
        }

        fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
            flow(options::char_typed(host, event.screen, event.c) || glue::char_typed(host, event.screen, event.c))
        }

        fn screen_closing(&self, host: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {
            glue::closed(host);
        }

        // ---- the server --------------------------------------------------------------

        /// Every recipe type goes to Horizon clients, vanilla's too (as JEI on NeoForge has
        /// every recipe sent), so the recipe screens show the world's data packs' recipes
        /// and the ones mods add only on the server, on any Horizon server with JEI.
        fn datapack_sync(&self, host: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
            let mut types: Vec<String> = host
                .registry_entries("minecraft:recipe_type")
                .unwrap_or_default()
                .iter()
                .map(|i| i.to_string())
                .filter(|t| !event.recipe_types.contains(t))
                .collect();
            types.sort();
            event.recipe_types.extend(types);
        }
    }
}
