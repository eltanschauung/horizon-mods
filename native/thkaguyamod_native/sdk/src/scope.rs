//! Sharp eyes. Reisen's Zoom key (the Zoom mod's) sees twice as far and Patchouli's half as far
//! again; and while Reisen holds the attack key with her gun in hand she looks through its scope, at
//! once, half as far again as her longest zoom. Scoped shots are a little smaller, hit a tenth harder
//! and fly further, and a charged one gets a hundredth more on top.
//!
//! The server says whose eyes a player has ([`SIGHT`]); the client says when it scopes ([`SCOPE`]).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use mod_api::{ClientHost, DrawContext, EquipmentSlot, Hand, InteractionKey, InteractionKeyMappingTriggeredEvent, PayloadBytes, PayloadId, ServerHost};

use crate::sdk::SpellHost;

/// To the client: [`REISEN`], [`PATCHOULI`] or 0. To the server: 1 as the scope comes up, 0 as it goes.
pub const SIGHT: &str = "thkaguyamod_native:sight";
pub const SCOPE: &str = "thkaguyamod_native:scope";

const REISEN: u8 = 1;
const PATCHOULI: u8 = 2;
const PATCHOULI_TAGS: [&str; 2] = ["lunatic.character.Patchouli_Knowledge", "lunatic.passive.patchouli_knowledge"];

/// The furthest the Zoom mod's wheel goes, and what the scope adds to Reisen's own furthest.
const ZOOM_MAX: f32 = 10.0;
const SCOPE_MORE: f32 = 1.5;
/// How quickly the longer zoom eases in and out, a second.
const EASE: f32 = 12.0;
/// Told again this often, in ticks: a client forgets as it changes worlds.
const TELL: u64 = 40;

pub const SIZE: f32 = 0.93;
pub const LIFE: i32 = 60;
const HARDER: f32 = 1.1;
/// A full charge scoped: this much on top of both.
const CHARGED: f32 = 0.01;

/// How much further the Zoom key sees for `sight`.
fn further(sight: u8) -> f32 {
    match sight {
        REISEN => 2.0,
        PATCHOULI => 1.5,
        _ => 1.0,
    }
}

fn scope_zoom() -> f32 {
    ZOOM_MAX * further(REISEN) * SCOPE_MORE
}

/// What a scoped shot's damage is multiplied by, `charge` from 0 to 1 (Flight's own bonus aside).
pub fn harder(charge: f32) -> f32 {
    HARDER * (1.0 + CHARGED * charge.clamp(0.0, 1.0))
}

#[derive(Default)]
struct Server {
    now: u64,
    told: HashMap<u128, u8>,
    scoped: HashSet<u128>,
}

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);

/// A client's word of its scope.
pub fn asked(player: u128, bytes: &[u8]) {
    if let Ok(mut s) = SERVER.lock() {
        if bytes == [1] {
            s.scoped.insert(player);
        } else {
            s.scoped.remove(&player);
        }
    }
}

pub fn scoped(player: u128) -> bool {
    SERVER.lock().is_ok_and(|s| s.scoped.contains(&player))
}

/// Each server tick: whose eyes everyone has, to those it matters to.
pub fn tick(host: &mut dyn ServerHost) {
    let Ok((now, told)) = SERVER.lock().map(|mut s| {
        s.now += 1;
        (s.now, if s.now % 10 == 0 { s.told.clone() } else { HashMap::new() })
    }) else {
        return;
    };
    if now % 10 != 0 {
        return;
    }
    let sights: HashMap<u128, u8> = host
        .casters()
        .iter()
        .map(|p| {
            let me = p.entity_id as u32;
            let sight = if crate::gun::is_reisen(host, me) {
                REISEN
            } else if PATCHOULI_TAGS.iter().any(|t| crate::seiga::has_tag(host, me, t)) {
                PATCHOULI
            } else {
                0
            };
            (p.uuid, sight)
        })
        .collect();
    for p in host.players().server_players() {
        let Some(sight) = sights.get(&p.uuid()).copied() else { continue };
        let was = told.get(&p.uuid()).copied().unwrap_or(0);
        if sight != was || (sight != 0 && now % TELL == 0) {
            let _ = p.send_payload(host, &PayloadId(SIGHT.into()), PayloadBytes(vec![sight]));
        }
    }
    if let Ok(mut s) = SERVER.lock() {
        s.scoped.retain(|id| sights.contains_key(id));
        s.told = sights;
    }
}

pub fn forget() {
    if let Ok(mut s) = SERVER.lock() {
        *s = Server::default();
    }
}

static MY_SIGHT: AtomicU8 = AtomicU8::new(0);
/// What the server was last told.
static SAID: AtomicBool = AtomicBool::new(false);
/// How far the longer zoom has eased in, 0 to 1, and when that was.
static EASED: Mutex<Option<(f32, Instant)>> = Mutex::new(None);

pub fn receive(bytes: &[u8]) {
    MY_SIGHT.store(bytes.first().copied().unwrap_or(0), Ordering::Relaxed);
}

pub fn client_clear() {
    MY_SIGHT.store(0, Ordering::Relaxed);
    SAID.store(false, Ordering::Relaxed);
}

fn gun_in_hand(host: &dyn ClientHost) -> bool {
    MY_SIGHT.load(Ordering::Relaxed) == REISEN
        && host
            .local_player()
            .and_then(|p| host.living(p.entity()))
            .and_then(|l| l.equipment(host, EquipmentSlot::MainHand))
            .is_some_and(|s| crate::moved::id(host, &s) == crate::gun::GUN)
}

/// Whether she looks through the scope now.
fn aiming(host: &dyn ClientHost) -> bool {
    MY_SIGHT.load(Ordering::Relaxed) == REISEN
        && host.playing()
        && host.mapping("key.attack").ok().flatten().is_some_and(|k| k.down)
        && gun_in_hand(host)
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let on = aiming(host);
    if SAID.swap(on, Ordering::Relaxed) != on {
        let _ = host.send_payload_to_server(&PayloadId(SCOPE.into()), PayloadBytes(vec![u8::from(on)]));
    }
}

/// The attack key is her scope while she holds the gun: it strikes and digs nothing.
pub fn clicked(host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> bool {
    if event.key != InteractionKey::Attack || event.hand != Hand::Main || !gun_in_hand(host) {
        return false;
    }
    event.swing_hand = false;
    true
}

pub fn zoom(host: &dyn ClientHost) -> Option<mod_api::Zoom> {
    let factor = scope_zoom();
    aiming(host).then_some(mod_api::Zoom { factor, smooth: false, turn: 1.0 / factor })
}

fn ease(at: f32, up: bool, seconds: f32) -> f32 {
    let to = if up { 1.0 } else { 0.0 };
    let next = at + (to - at) * (1.0 - (-seconds * EASE).exp());
    if (next - to).abs() < 0.002 { to } else { next }
}

/// How much further than the Zoom mod alone she sees now, while its key is held.
fn more() -> f32 {
    let at = EASED.lock().ok().and_then(|e| *e).map_or(0.0, |(a, _)| a);
    if at == 0.0 { 1.0 } else { further(MY_SIGHT.load(Ordering::Relaxed)).powf(at) }
}

pub fn view(host: &dyn ClientHost, degrees: f32) -> f32 {
    if MY_SIGHT.load(Ordering::Relaxed) == 0 {
        return degrees;
    }
    let up = host.playing() && host.is_down("zoom", "zoom") && !aiming(host);
    if let Ok(mut e) = EASED.lock() {
        let now = Instant::now();
        let (at, since) = e.unwrap_or((0.0, now));
        *e = Some((ease(at, up, now.duration_since(since).as_secs_f32().min(0.25)), now));
    }
    (degrees / more()).max(1.0)
}

/// What the longer zoom leaves of the mouse's turning, beside the Zoom mod's own.
pub fn turning(value: f64) -> f64 {
    if value >= 1.0 { value } else { value / f64::from(more()) }
}

/// The scope's reticle, over a hidden crosshair.
pub fn draw(host: &dyn ClientHost, out: &mut dyn DrawContext) {
    if !aiming(host) {
        return;
    }
    const DARK: u32 = 0xE010_1010;
    const RED: u32 = 0xFFE0_3030;
    let [w, h] = out.size();
    let (x, y, r) = (w / 2.0, h / 2.0, h * 0.42);
    const PARTS: usize = 64;
    let at = |i: usize, r: f32| {
        let a = i as f32 / PARTS as f32 * std::f32::consts::TAU;
        [x + a.cos() * r, y + a.sin() * r]
    };
    for i in 0..PARTS {
        out.quad([at(i, r), at(i + 1, r), at(i + 1, r + 2.0), at(i, r + 2.0)], DARK);
    }
    let gap = 6.0;
    for (a, b) in [(x - r, x - gap), (x + gap, x + r)] {
        out.fill([a, y - 0.25, b - a, 0.5], DARK);
    }
    for (a, b) in [(y - r, y - gap), (y + gap, y + r)] {
        out.fill([x - 0.25, a, 0.5, b - a], DARK);
    }
    out.fill([x - 0.75, y - 0.75, 1.5, 1.5], RED);
}

pub fn hides(host: &dyn ClientHost, layer: &str) -> bool {
    layer.ends_with("crosshair") && aiming(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn she_sees_further() {
        assert_eq!((further(REISEN), further(PATCHOULI), further(0)), (2.0, 1.5, 1.0));
        assert_eq!(scope_zoom(), 30.0);
    }

    #[test]
    fn scoped_shots_hit_harder_and_charged_ones_more() {
        assert_eq!(harder(0.0), 1.1);
        assert!((harder(1.0) - 1.111).abs() < 1e-6 && (harder(9.0) - 1.111).abs() < 1e-6);
    }

    #[test]
    fn the_longer_zoom_eases_in_and_all_the_way_out() {
        let mut at = 0.0;
        for _ in 0..60 {
            at = ease(at, true, 1.0 / 60.0);
        }
        assert_eq!(at, 1.0);
        assert!((0.0..1.0).contains(&ease(at, false, 0.05)));
        for _ in 0..60 {
            at = ease(at, false, 1.0 / 60.0);
        }
        assert_eq!(at, 0.0);
    }

    #[test]
    fn the_server_hears_the_scope() {
        asked(77_001, &[1]);
        assert!(scoped(77_001));
        asked(77_001, &[0]);
        assert!(!scoped(77_001));
    }
}
