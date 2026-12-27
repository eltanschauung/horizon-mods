// The world map (M): what the minimap has shown, pixel for pixel (so the same biome colours and
// shading), remembered and stitched together per world and
// dimension under the mod's data folder, region by region (see minimap::map_store: only nearby
// regions are held in full, files are read and written off the game thread). Drag to move,
// scroll to zoom, Space to centre on yourself, M or Escape to close. Also the minimap's info
// lines and mob markers.
use super::{Game, Screen};
use horizon_client::hud::HudBatch;
use minimap::map_store::{Store, Tile};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

pub(super) const MAP_KEY: &str = "world_map_key";
const CAPTURE_EVERY: Duration = Duration::from_millis(500);
const KEEP_EVERY: Duration = Duration::from_secs(1);
const BAR: f32 = 14.0;

#[derive(Default)]
struct State {
    scope: String,
    dim: String,
    store: Store,
    kept: Option<Instant>,
    captured: Option<Instant>,
    open: bool,
    close: bool,
    center: [f64; 2],
    scale: f32,
    dragging: bool,
    screen: std::cell::Cell<[f32; 2]>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static FACES: RefCell<HashMap<String, Option<[f32; 4]>>> = RefCell::new(HashMap::new());
}

// The front (-Z) face of a model's head, as fractions of its texture: the largest such face
// on the part named "head" and its children, else a part with "head" in its name, else the body.
fn head_face(model: &horizon_client::mobs::Part) -> Option<[f32; 4]> {
    fn all<'a>(p: &'a horizon_client::mobs::Part, out: &mut Vec<&'a horizon_client::mobs::Part>) {
        for c in &p.children {
            out.push(c);
            all(c, out);
        }
    }
    fn best(p: &horizon_client::mobs::Part, found: &mut Option<(f32, [f32; 4])>) {
        for poly in p.polygons.iter().filter(|q| q.normal[2] < -0.9) {
            let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for v in poly.vertices {
                r = [r[0].min(v[3]), r[1].min(v[4]), r[2].max(v[3]), r[3].max(v[4])];
            }
            let area = (r[2] - r[0]) * (r[3] - r[1]);
            if area > 0.0 && found.is_none_or(|f| area > f.0) {
                *found = Some((area, r));
            }
        }
        for c in &p.children {
            best(c, found);
        }
    }
    let mut parts = Vec::new();
    all(model, &mut parts);
    let rules: [&dyn Fn(&str) -> bool; 3] = [
        &|n| n == "head",
        &|n| n.contains("head"),
        &|n| matches!(n, "body" | "cube" | "inside_cube"),
    ];
    for rule in rules {
        for part in parts.iter().filter(|p| rule(&p.name)) {
            let mut found = None;
            best(part, &mut found);
            if let Some((_, r)) = found {
                return Some(r);
            }
        }
    }
    None
}

// Every Alice Dolls entity shows the Shanghai doll's face: the 4x4 front of the head on its
// 64x32 texture (pixels 4,4 to 8,8).
const DOLL_SPRITE: &str = "alice_dolls:entity/shanghai";
const DOLL_FACE: [f32; 4] = [4.0 / 64.0, 4.0 / 32.0, 8.0 / 64.0, 8.0 / 32.0];

// Generated from Touhou Mobs (thmobs-1db5e59 src/mobs.rs + models_gen.rs): each mob's textures and the
// front face of its model's head cube, as fractions of the texture (u0, v0, u1, v1).
const THMOBS_FACES: &[(&str, &[&str], [f32; 4])] = &[
    ("fairy", &["thmobs:entity/fairy_0", "thmobs:entity/fairy_1", "thmobs:entity/fairy_2"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("sunflower_fairy", &["thmobs:entity/fairy_10"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("cirno", &["thmobs:entity/cirno"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("rumia", &["thmobs:entity/rumia"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("toziko", &["thmobs:entity/toziko"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("wriggle", &["thmobs:entity/wriggle"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("reimu", &["thmobs:entity/reimu"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("sakuya", &["thmobs:entity/sakuya"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("sanae", &["thmobs:entity/sanae"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("miko", &["thmobs:entity/miko"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("rinnosuke", &["thmobs:entity/rinnosuke"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("cursed_decoy_doll", &["thmobs:entity/decoy"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("wakasagihime", &["thmobs:entity/wakasagihime"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("cirno_plus", &["thmobs:entity/cirno"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("rumia_plus", &["thmobs:entity/rumia"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("hina", &["thmobs:entity/hina"], [8.0 / 72.0, 8.0 / 64.0, 16.0 / 72.0, 16.0 / 64.0]),
    ("ice_fairy", &["thmobs:entity/fairy_ice"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("frost_fairy", &["thmobs:entity/fairy_ice"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("nether_fairy", &["thmobs:entity/fairy_zombie"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("moon_fairy", &["thmobs:entity/fairy_end_0", "thmobs:entity/fairy_end_1", "thmobs:entity/fairy_end_2"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("moon_sunflower_fairy", &["thmobs:entity/fairy_sunflower_end"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("crow_tengu", &["thmobs:entity/tengu_crow"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("old_crow_tengu", &["thmobs:entity/tengu_crow"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("hell_raven", &["thmobs:entity/hell_raven"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("marisa", &["thmobs:entity/marisa"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("reimu_hostile", &["thmobs:entity/reimu"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("yukari", &["thmobs:entity/yukari"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("classic_reimu", &["thmobs:entity/reimu"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_reimu_hostile", &["thmobs:entity/reimu"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_marisa", &["thmobs:entity/marisa"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("classic_yukari", &["thmobs:entity/yukari"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("yukari_great_doll", &["thmobs:entity/yukari"], [8.0 / 128.0, 8.0 / 64.0, 16.0 / 128.0, 16.0 / 64.0]),
    ("classic_cirno", &["thmobs:entity/cirno"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_rumia", &["thmobs:entity/rumia"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_toziko", &["thmobs:entity/toziko"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_wriggle", &["thmobs:entity/wriggle"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_sakuya", &["thmobs:entity/sakuya"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_sanae", &["thmobs:entity/sanae"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
    ("classic_miko", &["thmobs:entity/miko"], [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0]),
];

const WOODLAND_FAIRY_SKINS: [&str; 4] = [
    "thmobs_native:entity/fairy/fairy_blue",
    "thmobs_native:entity/fairy/fairy_red",
    "thmobs_native:entity/fairy/fairy_green",
    "thmobs_native:entity/fairy/fairy_yellow",
];

// A part of an atlas sprite, `f` in fractions of it.
fn sprite_part(game: &Game<'_>, sprite: &str, f: [f32; 4]) -> Option<[f32; 4]> {
    let r = game.gui.atlas.sprites.get(sprite)?;
    Some([
        r.u0 + (r.u1 - r.u0) * f[0],
        r.v0 + (r.v1 - r.v0) * f[1],
        r.u0 + (r.u1 - r.u0) * f[2],
        r.v0 + (r.v1 - r.v0) * f[3],
    ])
}

// Touhou Mobs draw their own models over a villager or allay template, so their icon comes
// from what the mod draws: the face of the texture it picks for that mob (same choice by id),
// the phantom's light ball and the familiars' glow as they are, the Hanabeeper's creeper face.
// The yin-yang orb has no single picture of itself and keeps the dot.
fn thmobs_face(game: &Game<'_>, kind: &str, id: u32) -> Option<[f32; 4]> {
    match kind {
        "phantom" => sprite_part(game, "thmobs:entity/shot/light", [0.0, 0.0, 0.5, 1.0]),
        "familiar" | "ice_familiar" => sprite_part(game, "thmobs:entity/familiar", [0.0, 0.0, 1.0, 1.0]),
        "hanabeeper" => sprite_part(game, "entity/creeper/creeper", [0.125, 0.25, 0.25, 0.5]),
        "woodland_fairy" => sprite_part(
            game,
            WOODLAND_FAIRY_SKINS[id as usize % WOODLAND_FAIRY_SKINS.len()],
            [0.125, 0.125, 0.25, 0.25],
        ),
        _ => {
            let (_, textures, face) = THMOBS_FACES.iter().find(|e| e.0 == kind)?;
            let i = if kind == "moon_fairy" {
                // mobs::start_of with the moon fairy's starts [1, 2, 3], then form % 3.
                [1usize, 2, 3][(id as usize).wrapping_mul(2_654_435_761) % 3] % 3
            } else {
                id as usize % textures.len()
            };
            sprite_part(game, textures[i], *face)
        }
    }
}

fn face_uv(game: &Game<'_>, m: &horizon_client::mobs::Mob) -> Option<[f32; 4]> {
    if let Some(kind) = m.kind.id.strip_prefix("thmobs:") {
        return thmobs_face(game, kind, m.id);
    }
    if m.kind.id.starts_with("alice_dolls")
        && let Some(r) = game.gui.atlas.sprites.get(DOLL_SPRITE)
    {
        let f = DOLL_FACE;
        return Some([
            r.u0 + (r.u1 - r.u0) * f[0],
            r.v0 + (r.v1 - r.v0) * f[1],
            r.u0 + (r.u1 - r.u0) * f[2],
            r.v0 + (r.v1 - r.v0) * f[3],
        ]);
    }
    let f = FACES.with_borrow_mut(|c| *c.entry(m.kind.id.clone()).or_insert_with(|| head_face(&m.kind.model)))?;
    let sprites = &game.gui.atlas.sprites;
    let r = m.skin.as_deref().and_then(|s| sprites.get(s)).or_else(|| sprites.get(&m.kind.texture))?;
    Some([
        r.u0 + (r.u1 - r.u0) * f[0],
        r.v0 + (r.v1 - r.v0) * f[1],
        r.u0 + (r.u1 - r.u0) * f[2],
        r.v0 + (r.v1 - r.v0) * f[3],
    ])
}

fn mob_name(m: &horizon_client::mobs::Mob) -> String {
    m.custom_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| pretty(&m.kind.id))
}

// Hostile red, passive green, or None when that kind is switched off.
fn mob_color(settings: &minimap::runtime::Settings, m: &horizon_client::mobs::Mob) -> Option<u32> {
    let hostile = m.kind.category == "monster";
    let passive = matches!(m.kind.category.as_str(), "creature" | "ambient" | "water_creature" | "water_ambient" | "underground_water_creature" | "axolotls");
    if hostile && settings.show_hostile {
        Some(0xff40_40ff)
    } else if passive && settings.show_passive {
        Some(0xff50_e050)
    } else {
        None
    }
}

fn folder(game: &Game<'_>, scope: &str, dim: &str) -> PathBuf {
    let world = scope.trim_start_matches("waypoints-").trim_end_matches(".json");
    game.native_data_dir(minimap::runtime::ID)
        .join(format!("worldmap-{world}"))
        .join(dim.replace([':', '/', '\\'], "_"))
}

// Takes the minimap's freshly composed image into the store: each fully drawn pixel (alpha 255;
// unknown chunks and the rim are not) gives the colour of the block it shows. Runs at the head
// of native_render_frame_pre, which extras_frame calls right after update_minimap queued the
// image as the upload patch for the "horizon/minimap" sprite; at most twice a second.
pub(super) fn capture(game: &Game<'_>) {
    const SIZE: usize = horizon_client::minimap::SIZE;
    if STATE.with_borrow(|s| s.scope.is_empty() || s.captured.is_some_and(|t| t.elapsed() < CAPTURE_EVERY)) {
        return;
    }
    let Some(view) = game.composed_minimap_view() else { return };
    let Some(rect) = game.gui.atlas.sprites.get(horizon_client::hud::MINIMAP_SPRITE).copied() else {
        return;
    };
    let (aw, ah) = (game.gui.atlas.width as f32, game.gui.atlas.height as f32);
    let (px, py) = ((rect.u0 * aw).round() as u32, (rect.v0 * ah).round() as u32);
    let Some(patch) = game.map_patches.iter().rev().find(|p| {
        p.x == px && p.y == py && p.width as usize == SIZE && p.height as usize == SIZE
    }) else {
        return;
    };
    let image = &patch.rgba;
    if image.len() < SIZE * SIZE * 4 {
        return;
    }
    STATE.with_borrow_mut(|s| {
        s.captured = Some(Instant::now());
        // project() is linear: invert it from where one block east and one block south land.
        let size = SIZE as f32;
        let (ex, ey) = view.project(view.x + 1.0, view.z, size);
        let (sx, sy) = view.project(view.x, view.z + 1.0, size);
        let det = f64::from(ex) * f64::from(sy) - f64::from(sx) * f64::from(ey);
        if det.abs() < 1e-9 {
            return;
        }
        let half = SIZE as f64 / 2.0;
        let mut touched: HashMap<(i32, i32), Box<Tile>> = HashMap::new();
        let mut last: Option<(i32, i32)> = None;
        for j in 1..SIZE - 1 {
            for i in 1..SIZE - 1 {
                let o = (j * SIZE + i) * 4;
                if image[o + 3] != 255 {
                    continue;
                }
                let (u, v) = (i as f64 + 0.5 - half, j as f64 + 0.5 - half);
                let dx = (u * f64::from(sy) - v * f64::from(sx)) / det;
                let dz = (v * f64::from(ex) - u * f64::from(ey)) / det;
                let (x, z) = ((view.x + dx).floor() as i32, (view.z + dz).floor() as i32);
                let key = (x >> 4, z >> 4);
                if last != Some(key) && !touched.contains_key(&key) {
                    let tile = s.store.tile(key).map_or_else(Tile::new, |t| Box::new(t.clone()));
                    touched.insert(key, tile);
                }
                last = Some(key);
                if let Some(t) = touched.get_mut(&key) {
                    t.set(((z & 15) * 16 + (x & 15)) as usize, [image[o], image[o + 1], image[o + 2]]);
                }
            }
        }
        for (key, tile) in touched {
            s.store.put(key, tile);
        }
    });
}

pub(super) fn tick(game: &mut Game<'_>) {
    use minimap::runtime::ID;
    if !game.on(ID) {
        return;
    }
    let close = STATE.with_borrow_mut(|s| std::mem::take(&mut s.close));
    if close {
        game.mod_screen_close(ID);
    }
    let Some(p) = game.native_player() else { return };
    let scope = super::minimap_waypoints::scope(game);
    let dim = game.dim.id().to_owned();
    let wants_open = game.screen == Screen::Playing && game.consume_click(ID, MAP_KEY);
    let g: &Game<'_> = game;
    STATE.with_borrow_mut(|s| {
        if s.scope != scope || s.dim != dim {
            let store = std::mem::take(&mut s.store);
            *s = State { scope: scope.clone(), dim: dim.clone(), scale: s.scale, store, ..State::default() };
            s.store.open(folder(g, &scope, &dim));
        }
        s.store.pump();
        let now = Instant::now();
        let center = ((p.x.floor() as i32) >> 4, (p.z.floor() as i32) >> 4);
        if s.kept.is_none_or(|t| now.duration_since(t) > KEEP_EVERY) {
            s.kept = Some(now);
            let wanted = wanted_regions(s, center);
            s.store.keep(&wanted);
        }
        if wants_open {
            s.center = [p.x, p.z];
            if s.scale <= 0.0 {
                s.scale = 1.0;
            }
            s.open = true;
            s.dragging = false;
            s.kept = None;
        }
    });
    if wants_open && !game.mod_screen_open(ID) {
        STATE.with_borrow_mut(|s| s.open = false);
    }
}

// The regions held in full: the 3x3 around the player, then, while the map is open and zoomed
// in to 1/2 or closer, the ones on screen, nearest the centre first (the store keeps at most 25).
fn wanted_regions(s: &State, player_chunk: (i32, i32)) -> Vec<(i32, i32)> {
    let pr = (player_chunk.0 >> 5, player_chunk.1 >> 5);
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(32);
    for dz in -1..=1 {
        for dx in -1..=1 {
            out.push((pr.0 + dx, pr.1 + dz));
        }
    }
    out.sort_by_key(|r| (r.0 - pr.0).abs() + (r.1 - pr.1).abs());
    if s.open && s.scale >= 0.5 {
        let [w, h] = s.screen.get();
        let (hw, hh) = (f64::from(w / 2.0 / s.scale), f64::from((h / 2.0 - BAR) / s.scale));
        let block_region = |b: f64| (b.floor() as i32) >> 9;
        let (cx, cz) = (block_region(s.center[0]), block_region(s.center[1]));
        let mut view = Vec::new();
        for rz in block_region(s.center[1] - hh)..=block_region(s.center[1] + hh) {
            for rx in block_region(s.center[0] - hw)..=block_region(s.center[0] + hw) {
                if !out.contains(&(rx, rz)) {
                    view.push((rx, rz));
                }
            }
        }
        view.sort_by_key(|r| (r.0 - cx).abs().max((r.1 - cz).abs()));
        out.extend(view);
    }
    out
}

fn active(game: &Game<'_>, s: &State, screen: &mod_api::ScreenView<'_>) -> bool {
    s.open && screen.id == "mod" && game.mod_screen() == Some(minimap::runtime::ID)
}

pub(super) fn is_open(game: &Game<'_>, screen: &mod_api::ScreenView<'_>) -> bool {
    STATE.with_borrow(|s| active(game, s, screen))
}

fn pretty(id: &str) -> String {
    let name = id.rsplit(':').next().unwrap_or(id);
    name.split(['_', '/'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn biome_at(game: &Game<'_>, x: i32, y: i32, z: i32) -> Option<String> {
    let chunk = game.world.chunks.get(&(x >> 4, z >> 4))?;
    let y = y.clamp(game.world.bottom_y(), game.world.top_y() - 1);
    let biome = game.res.biomes().list.get(chunk.biome(x, y, z) as usize)?;
    Some(pretty(&biome.name))
}

fn facing(yaw: f32) -> &'static str {
    let y = yaw.rem_euclid(360.0);
    ["South (+Z)", "West (-X)", "North (-Z)", "East (+X)"][(((y + 45.0) / 90.0) as usize) % 4]
}

// The HUD packs colours as 0xAABBGGRR; the store keeps 0xffRRGGBB (0 = unknown).
fn abgr(c: u32) -> u32 {
    if c == 0 { 0 } else { 0xff00_0000 | (c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff) }
}

fn colour_at(s: &State, x: i32, z: i32) -> u32 {
    abgr(s.store.colour(x, z))
}

pub(super) fn info_lines(game: &Game<'_>, settings: &minimap::runtime::Settings) -> Option<String> {
    let p = game.native_player()?;
    let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let mut lines = Vec::new();
    if settings.show_coordinates {
        lines.push(format!("{x} {y} {z}"));
    }
    if settings.show_facing {
        lines.push(format!("Facing {}", facing(p.yaw)));
    }
    if settings.show_biome
        && let Some(b) = biome_at(game, x, y, z)
    {
        lines.push(b);
    }
    if settings.show_dimension {
        lines.push(pretty(game.dim.id()));
    }
    let t = game.world.day_time.rem_euclid(24000);
    let clock = format!("{:02}:{:02}", (t / 1000 + 6) % 24, (t % 1000) * 60 / 1000);
    let day = game.world.day_time.div_euclid(24000) + 1;
    match (settings.show_time, settings.show_day) {
        (true, true) => lines.push(format!("Day {day}, {clock}")),
        (true, false) => lines.push(clock),
        (false, true) => lines.push(format!("Day {day}")),
        _ => {}
    }
    if settings.show_light {
        let light = game.world.light(x, (p.y + 0.1).floor() as i32, z);
        lines.push(format!("Light {} (sky {})", light & 15, light >> 4));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub(super) fn mob_markers(game: &Game<'_>, settings: &minimap::runtime::Settings) {
    use minimap::state::{MARKERS, Marker};
    if !(settings.show_hostile || settings.show_passive) {
        return;
    }
    let (size, _) = settings.view();
    let Some(view) = game.composed_minimap_view() else { return };
    let partial = game.clock.camera_fraction();
    let radius = size / 2.0 - 3.0;
    let mut dots = Vec::new();
    for m in game.mobs.iter().filter(|m| m.kind.id != "minecraft:player" && !m.is_invisible()) {
        let Some(color) = mob_color(settings, m) else { continue };
        let (x, y) = view.project(
            m.previous.x + (m.position.x - m.previous.x) * partial,
            m.previous.z + (m.position.z - m.previous.z) * partial,
            size,
        );
        let inside = if settings.round { x.hypot(y) <= radius } else { x.abs().max(y.abs()) <= radius };
        if inside {
            let name = if settings.show_mob_names { mob_name(m) } else { String::new() };
            let face = if settings.mob_heads { face_uv(game, m) } else { None };
            let k = settings.icon_scale();
            let (color, size) = if face.is_some() { (0xffffffff, 5.0 * k) } else { (color, 3.0 * k) };
            dots.push(Marker { x, y, face, hat: None, color, label: String::new(), size, name });
        }
    }
    MARKERS.with_borrow_mut(|v| {
        dots.append(v);
        *v = dots;
    });
}

pub(super) fn draw(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, batch: &mut HudBatch) {
    STATE.with_borrow(|s| {
        if !active(game, s, screen) {
            return;
        }
        let a = &game.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        s.screen.set([w, h]);
        batch.fill(a, 0.0, 0.0, w, h, 0xff101010);
        let scale = s.scale.max(0.125);
        let cell = scale.max(2.0);
        let top = BAR;
        let bottom = h - BAR;
        let to_world = |sx: f32, sy: f32| {
            (
                s.center[0] + f64::from((sx - w / 2.0) / scale),
                s.center[1] + f64::from((sy - (top + bottom) / 2.0) / scale),
            )
        };
        let mut sy = top;
        while sy < bottom {
            let ch = cell.min(bottom - sy);
            let mut run: Option<(f32, u32)> = None;
            let mut sx = 0.0;
            while sx < w {
                let (bx, bz) = to_world(sx + cell / 2.0, sy + ch / 2.0);
                let c = colour_at(s, bx.floor() as i32, bz.floor() as i32);
                match run {
                    Some((_, rc)) if rc == c => {}
                    Some((start, rc)) => {
                        if rc != 0 {
                            batch.fill(a, start, sy, sx - start, ch, rc);
                        }
                        run = Some((sx, c));
                    }
                    None => run = Some((sx, c)),
                }
                sx += cell;
            }
            if let Some((start, rc)) = run
                && rc != 0
            {
                batch.fill(a, start, sy, w - start, ch, rc);
            }
            sy += cell;
        }
        let to_screen = |x: f64, z: f64| {
            (
                w / 2.0 + ((x - s.center[0]) as f32) * scale,
                (top + bottom) / 2.0 + ((z - s.center[1]) as f32) * scale,
            )
        };
        let on_map = |x: f32, y: f32| x >= 0.0 && x <= w && y >= top && y <= bottom;
        super::minimap_waypoints::for_each_waypoint(game, |point, _, glyph, color| {
            let (x, y) = to_screen(point[0], point[2]);
            if on_map(x, y) {
                let mut letter = [0; 4];
                super::minimap_waypoints::draw_badge(batch, a, [x, y], glyph.encode_utf8(&mut letter), color, 10.0);
            }
        });
        let settings = minimap::runtime::settings(|key| game.setting(minimap::runtime::ID, key));
        let k = settings.icon_scale();
        let head = (scale * 1.5).clamp(4.0, 8.0) * k;
        let dot = 3.0 * k;
        for m in game.mobs.iter().filter(|m| m.kind.id != "minecraft:player" && !m.is_invisible()) {
            let Some(color) = mob_color(&settings, m) else { continue };
            let (x, y) = to_screen(m.position.x, m.position.z);
            if !on_map(x, y) {
                continue;
            }
            let face = if settings.mob_heads { face_uv(game, m) } else { None };
            let below = if let Some([u0, v0, u1, v1]) = face {
                batch.fill(a, x - head / 2.0 - 0.5, y - head / 2.0 - 0.5, head + 1.0, head + 1.0, 0xff000000);
                let r = horizon_client::hud::Rect { u0, v0, u1, v1, w: 8, h: 8 };
                batch.rect_uv(x - head / 2.0, y - head / 2.0, head, head, r, 0xffffffff);
                head / 2.0 + 1.0
            } else {
                batch.fill(a, x - dot / 2.0 - 0.5, y - dot / 2.0 - 0.5, dot + 1.0, dot + 1.0, 0xff000000);
                batch.fill(a, x - dot / 2.0, y - dot / 2.0, dot, dot, color);
                dot / 2.0 + 1.0
            };
            if settings.show_mob_names {
                let name = mob_name(m);
                let nw = HudBatch::text_width(a, &name) * 0.5;
                let (tx, ty) = ((x - nw / 2.0).round(), y + below);
                let start = batch.vertices.len();
                batch.text(a, &name, tx, ty, 0xffffffff, true);
                batch.scale_since(start, tx, ty, 0.5, 0.5);
            }
        }
        for m in game.mobs.iter().filter(|m| settings.show_players && m.kind.id == "minecraft:player" && !m.is_invisible()) {
            let (x, y) = to_screen(m.position.x, m.position.z);
            if on_map(x, y) {
                batch.fill(a, x - 2.0, y - 2.0, 4.0, 4.0, 0xff000000);
                batch.fill(a, x - 1.5, y - 1.5, 3.0, 3.0, 0xffff_ff55);
            }
        }
        if let Some(p) = game.native_player() {
            let (x, y) = to_screen(p.x, p.z);
            if on_map(x, y) {
                let yaw = p.yaw.to_radians();
                let (dx, dy) = (-yaw.sin(), yaw.cos());
                for i in 1..=4 {
                    let f = i as f32 * 1.2;
                    batch.fill(a, x + dx * f - 1.0, y + dy * f - 1.0, 2.0, 2.0, 0xffffffff);
                }
                batch.fill(a, x - 2.5, y - 2.5, 5.0, 5.0, 0xff000000);
                batch.fill(a, x - 2.0, y - 2.0, 4.0, 4.0, 0xffffffff);
            }
        }
        batch.fill(a, 0.0, 0.0, w, top, 0xd0000000);
        batch.fill(a, 0.0, bottom, w, h - bottom, 0xd0000000);
        let title = format!("World Map - {}", pretty(game.dim.id()));
        batch.text(a, &title, 4.0, 3.0, 0xffffffff, true);
        let help = "Drag: move   Scroll: zoom   Space: centre   M / Esc: close";
        let hw = HudBatch::text_width(a, help) * 0.5;
        let start = batch.vertices.len();
        batch.text(a, help, w - hw - 4.0, 4.0, 0xffaaaaaa, true);
        batch.scale_since(start, w - hw - 4.0, 4.0, 0.5, 0.5);
        let [mx, my] = screen.mouse;
        if on_map(mx, my) {
            let (bx, bz) = to_world(mx, my);
            let (bx, bz) = (bx.floor() as i32, bz.floor() as i32);
            let py = game.native_player().map_or(64, |p| p.y.floor() as i32);
            let mut text = format!("{bx}, {bz}");
            if let Some(b) = biome_at(game, bx, py, bz) {
                text = format!("{text}   {b}");
            }
            batch.text(a, &text, 4.0, bottom + 3.0, 0xffffffff, true);
        }
        let zoom = if scale >= 1.0 { format!("{scale:.0}x") } else { format!("1/{:.0}x", 1.0 / scale) };
        let zw = HudBatch::text_width(a, &zoom);
        batch.text(a, &zoom, w - zw - 4.0, bottom + 3.0, 0xffaaaaaa, true);
    });
}

pub(super) fn press(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    STATE.with_borrow_mut(|s| {
        if active(game, s, screen) {
            *canceled = true;
            s.dragging = button == 0;
        }
    });
}

pub(super) fn drag(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, delta: [f32; 2], canceled: &mut bool) {
    STATE.with_borrow_mut(|s| {
        if active(game, s, screen) {
            *canceled = true;
            if button == 0 && s.dragging {
                let scale = f64::from(s.scale.max(0.125));
                s.center[0] -= f64::from(delta[0]) / scale;
                s.center[1] -= f64::from(delta[1]) / scale;
            }
        }
    });
}

pub(super) fn release(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, canceled: &mut bool) {
    STATE.with_borrow_mut(|s| {
        if active(game, s, screen) {
            *canceled = true;
            s.dragging = false;
        }
    });
}

pub(super) fn wheel(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, scroll: [f64; 2], canceled: &mut bool) {
    STATE.with_borrow_mut(|s| {
        if !active(game, s, screen) {
            return;
        }
        *canceled = true;
        if scroll[1] == 0.0 {
            return;
        }
        let old = s.scale.max(0.125);
        let new = if scroll[1] > 0.0 { old * 2.0 } else { old / 2.0 }.clamp(0.125, 16.0);
        let [w, h] = s.screen.get();
        let [mx, my] = screen.mouse;
        let (ox, oy) = (f64::from(mx - w / 2.0), f64::from(my - h / 2.0));
        s.center[0] += ox / f64::from(old) - ox / f64::from(new);
        s.center[1] += oy / f64::from(old) - oy / f64::from(new);
        s.scale = new;
    });
}

pub(super) fn key(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, key: &str, canceled: &mut bool) {
    STATE.with_borrow_mut(|s| {
        if !active(game, s, screen) {
            return;
        }
        if key.ends_with("escape") {
            s.open = false;
            return;
        }
        *canceled = true;
        if key == "key.keyboard.m" {
            s.open = false;
            s.close = true;
        } else if key == "key.keyboard.space" {
            if let Some(p) = game.native_player() {
                s.center = [p.x, p.z];
            }
        }
    });
}
