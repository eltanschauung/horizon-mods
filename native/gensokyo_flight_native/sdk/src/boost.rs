//! Boost flight, for a player another mod grants it to (an attachment, `gensokyo_flight:boost`,
//! holding the PE they can spend): Shift dashes, Caps Lock toggles the assault boost, A or D in it
//! strafes and dodges, jump climbs, and W, A, S or D in the air drifts down slowly. What it costs goes back
//! to the granting mod (`gensokyo_flight:boost_spent`), and it says when an assault boost ends in
//! a kick (the player tag `gensokyo_flight.kicked`); while one goes on, the player wears the tag
//! `gensokyo_flight.assault`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, ClientHost, Compound, Holder, PayloadBytes,
    PayloadId, PlayerRef, ServerHost, Tag,
};

/// The PE scale the costs are reckoned on: a full heart.
const HEART: f32 = 350.0;


pub(crate) const HOVER: f32 = 0.45;
pub(crate) const CLIMB: f32 = 0.42;
pub(crate) const SLOW_FALL: f32 = -0.1;
pub(crate) const QUICK_BOOST: f32 = 3.2;
pub(crate) const ASSAULT: f32 = 1.1 * 1.25;
/// An A or D press in an assault boost: one quick sideways burst, as a Shift dash to the side but
/// half as strong, over in a few ticks (about SIDE_DODGE / (1 - SIDE_FADE) blocks), a little forward.
/// Held keys do nothing more; a new press waits for the recharge.
pub(crate) const SIDE_DODGE: f32 = QUICK_BOOST / 2.0;
pub(crate) const SIDE_FORWARD: f32 = 0.3;
pub(crate) const SIDE_FADE: f32 = 0.5;
const QUICK_WAIT: u8 = 10;
/// One recharge for both sides after an A or D burst: a second.
const SIDE_WAIT: u8 = 20;
/// How fast boost flight lets you drift down with a direction key held.
pub(crate) const BOOST_FALL: f32 = -0.35;
const ALOFT: u8 = 20;
const CARRY: u8 = 12;
pub(crate) const AIR_PE: f32 = 0.5;
pub(crate) const CLIMB_PE: f32 = 2.0;
pub(crate) const QUICK_PE: f32 = HEART / 15.0;
pub(crate) const ASSAULT_PE: f32 = HEART / 17.5;
pub(crate) const ASSAULT_START: f32 = 4.0;
pub(crate) const SIDE_PE: f32 = QUICK_PE / 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ask {
    pub forward: i8,
    pub left: i8,
    pub climb: bool,
    pub grounded: bool,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spent {
    pub climb: u8,
    pub quick: u8,
    pub assault: u8,
    pub side: u8,
    pub in_assault: bool,
    pub air: u8,
    /// The assault boost ended by Caps Lock: the kick.
    pub kick: u8,
}

impl Spent {
    pub(crate) fn encode(&self) -> Vec<u8> {
        vec![self.climb, self.quick, self.assault, self.side, u8::from(self.in_assault), self.air, self.kick]
    }

    pub(crate) fn decode(b: &[u8]) -> Option<Self> {
        let [climb, quick, assault, side, ab, rest @ ..] = b else { return None };
        let air = rest.first().copied().unwrap_or(0);
        let kick = rest.get(1).copied().unwrap_or(0);
        Some(Self { climb: *climb, quick: *quick, assault: *assault, side: *side, in_assault: *ab != 0, air, kick })
    }

    pub(crate) fn pe(&self) -> f32 {
        f32::from(self.air) * AIR_PE / 20.0
            + f32::from(self.climb) * CLIMB_PE / 20.0
            + f32::from(self.quick) * QUICK_PE
            + f32::from(self.assault) * ASSAULT_PE / 20.0
            + f32::from(self.side) * SIDE_PE
    }

    fn any(&self) -> bool {
        self.climb + self.quick + self.assault + self.side + self.air + self.kick > 0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Flight {
    pub assault: bool,
    /// Ticks since this assault boost began; touching the ground after the first few ends it.
    assault_age: u16,
    /// What is left of an A or D kick's speed in an assault boost.
    side_carry: [f32; 3],
    /// Ticks since the client last told the server its state.
    unsent: u8,
    /// Creative: no boost waits.
    pub creative: bool,
    shift_was: bool,
    caps_was: bool,
    climb_was: bool,
    tap: u8,
    left_was: i8,
    quick_wait: [u8; 4],
    side_wait: u8,
    aloft: u8,
    ask: Ask,
    boost: Option<[f32; 3]>,
    spent: Spent,
    assault_sent: bool,
}

/// The push for a tick of falling with W, A, S or D held and no flight: down no faster than a slow
/// drift, carried the way the keys point.
pub(crate) fn glide(v: [f32; 3], yaw: f32, forward: i8, left: i8) -> [f32; 3] {
    let d = flat(yaw, f32::from(forward), f32::from(left));
    let fall = if v[1] < SLOW_FALL { SLOW_FALL / 0.98 + 0.08 - v[1] } else { 0.0 };
    [d[0] * HOVER / 0.91 - v[0], fall, d[2] * HOVER / 0.91 - v[2]]
}

fn flat(yaw: f32, forward: f32, left: f32) -> [f32; 3] {
    let y = yaw.to_radians();
    let (s, c) = y.sin_cos();
    let f = [-s, 0.0, c];
    let l = [c, 0.0, s];
    let v = [f[0] * forward + l[0] * left, 0.0, f[2] * forward + l[2] * left];
    let n = (v[0] * v[0] + v[2] * v[2]).sqrt();
    if n < 1.0e-6 { [0.0; 3] } else { [v[0] / n, 0.0, v[2] / n] }
}

fn look(yaw: f32, pitch: f32) -> [f32; 3] {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

fn direction_index(forward: i8, left: i8) -> Option<usize> {
    match (forward, left) {
        (1, _) => Some(0),
        (-1, _) => Some(2),
        (0, 1) => Some(1),
        (0, -1) => Some(3),
        _ => None,
    }
}

impl Flight {
    pub(crate) fn keys(&mut self, ask: Ask, shift: bool, caps: bool, pe: f32) {
        self.ask = ask;
        self.tap = self.tap.saturating_sub(1);
        for w in self.quick_wait.iter_mut().chain([&mut self.side_wait]) {
            *w = w.saturating_sub(1);
        }
        if self.creative {
            self.quick_wait = [0; 4];
            self.side_wait = 0;
        }
        self.aloft = self.aloft.saturating_sub(1);
        let dash = shift && !self.shift_was;
        self.shift_was = shift;
        let toggle = caps && !self.caps_was;
        self.caps_was = caps;
        let jumped = ask.climb && !self.climb_was;
        self.climb_was = ask.climb;
        let afford = |c: f32| pe >= c;
        if toggle {
            if self.assault {
                self.assault = false;
                self.side_carry = [0.0; 3];
            } else if afford(ASSAULT_START) {
                self.assault = true;
            }
        } else if jumped && self.assault {
            self.assault = false;
        }
        self.assault_age = if self.assault { self.assault_age.saturating_add(1) } else { 0 };
        if self.assault && ask.grounded && self.assault_age > 10 {
            self.assault = false;
            self.side_carry = [0.0; 3];
        }
        if dash && !self.assault {
            let (forward, left) = if ask.forward == 0 && ask.left == 0 { (1, 0) } else { (ask.forward, ask.left) };
            if let Some(i) = direction_index(forward, left)
                && self.quick_wait[i] == 0
                && afford(QUICK_PE)
            {
                self.quick_wait[i] = QUICK_WAIT;
                let d = if (forward, left) == (1, 0) { look(ask.yaw, ask.pitch) } else { flat(ask.yaw, f32::from(forward), f32::from(left)) };
                self.boost = Some(d.map(|c| c * QUICK_BOOST));
                self.aloft = ALOFT;
                self.spent.quick += 1;
            }
        }
        if self.assault {
            if pe <= 0.0 {
                self.assault = false;
            } else {
                self.spent.assault += 1;
                let side = ask.left != 0 && ask.left != self.left_was;
                if side && self.side_wait == 0 && afford(SIDE_PE) {
                    self.side_wait = SIDE_WAIT;
                    let d = flat(ask.yaw, 0.0, f32::from(ask.left));
                    let f = flat(ask.yaw, 1.0, 0.0);
                    self.side_carry = [0, 1, 2].map(|i| d[i] * SIDE_DODGE + f[i] * SIDE_FORWARD);
                    self.spent.side += 1;
                }
            }
        }
        self.left_was = ask.left;
        if ask.climb && !self.assault && pe > 0.0 {
            self.spent.climb += 1;
        } else if !self.assault && !ask.grounded && pe > 0.0 {
            self.spent.air += 1;
        }
    }

    pub(crate) fn push(&mut self, v: [f32; 3], pe: f32) -> Option<[f32; 3]> {
        let a = self.ask;
        let boost = self.boost.take();
        let across = |t: f32, v: f32| t / 0.91 - v;
        let up = |t: f32, v: f32| t / 0.98 + 0.08 - v;
        let mut p = [0.0f32; 3];
        if self.assault {
            // Forward along the look only; A or D is a kick that fades, never a held drift.
            let l = look(a.yaw, a.pitch);
            let k = boost.unwrap_or([0.0; 3]);
            let c = self.side_carry;
            self.side_carry = c.map(|x| if x.abs() < 0.02 { 0.0 } else { x * SIDE_FADE });
            let t = [0, 1, 2].map(|i| l[i] * ASSAULT + k[i] + c[i]);
            p = [across(t[0], v[0]), up(t[1], v[1]), across(t[2], v[2])];
            return Some(p.map(|c| c.clamp(-3.9, 3.9)));
        } else {
            if a.grounded && boost.is_none() && !a.climb {
                return None;
            }
            let moving = a.forward != 0 || a.left != 0;
            let carrying = self.aloft > ALOFT - CARRY;
            if !carrying {
                let d = if moving { flat(a.yaw, f32::from(a.forward), f32::from(a.left)) } else { [0.0; 3] };
                p[0] = across(d[0] * HOVER, v[0]);
                p[2] = across(d[2] * HOVER, v[2]);
            }
            if a.climb && pe > 0.0 {
                p[1] = up(CLIMB, v[1]);
            } else if self.aloft > 0 {
                p[1] = up(0.0, v[1]);
            } else if moving && v[1] < BOOST_FALL {
                p[1] = up(BOOST_FALL, v[1]);
            }
        }
        if let Some(b) = boost {
            for i in 0..3 {
                p[i] += b[i];
            }
        }
        Some(p.map(|c| c.clamp(-3.9, 3.9)))
    }

    pub(crate) fn take_spent(&mut self) -> Option<Spent> {
        let mut s = std::mem::take(&mut self.spent);
        s.in_assault = self.assault;
        self.unsent = self.unsent.saturating_add(1);
        let send = s.any() || s.in_assault != self.assault_sent || self.unsent >= 20;
        self.assault_sent = s.in_assault;
        if send {
            self.unsent = 0;
        }
        send.then_some(s)
    }

    pub(crate) fn end_assault(&mut self) {
        self.assault = false;
    }

    /// Alt and a left click in an assault boost: the lance thrust plays at once and the boost ends,
    /// carrying its speed a little way.
    pub(crate) fn kick(&mut self) -> bool {
        if !self.assault {
            return false;
        }
        self.assault = false;
        self.side_carry = [0.0; 3];
        self.spent.kick = 1;
        self.aloft = ALOFT;
        true
    }
}


pub const STATE: &str = "gensokyo_flight_native:boost";
pub const SPENT: &str = "gensokyo_flight_native:boost_spent";
const ASSAULT_TAG: &str = "gensokyo_flight.assault";
/// Set when Caps Lock ends an assault boost, for the granting mod to answer and clear.
const KICK_TAG: &str = "gensokyo_flight.kick";
const KICKED_TAG: &str = "gensokyo_flight.kicked";
pub(crate) const CAPS_LOCK: &str = "key.keyboard.caps.lock";
const CROUCH: [&str; 2] = ["key.keyboard.left.alt", "key.keyboard.right.alt"];

/// What the granting mod allows: the PE that can be spent now, and whether the boost is on.
static GRANT: AttachmentType<(i32, bool)> = AttachmentType {
    namespace: "gensokyo_flight",
    name: "boost",
    default: || (0, false),
    codec: Some(AttachmentCodec { encode: encode_grant, decode: decode_grant }),
    copy_on_death: false,
    sync: false,
};

fn encode_grant(g: &(i32, bool)) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Int(g.0)), ("on".into(), Tag::Byte(i8::from(g.1)))].into())
}

fn decode_grant(data: &Compound) -> Result<(i32, bool), AttachmentError> {
    match (data.get(&"pe".into()), data.get(&"on".into())) {
        (Some(Tag::Int(pe)), Some(Tag::Byte(on))) => Ok((*pe, *on != 0)),
        _ => Err(AttachmentError::Decode),
    }
}

/// PE spent, for the granting mod to take from its heart.
static OWED: AttachmentType<f32> = AttachmentType {
    namespace: "gensokyo_flight",
    name: "boost_spent",
    default: || 0.0,
    codec: Some(AttachmentCodec { encode: encode_owed, decode: decode_owed }),
    copy_on_death: false,
    sync: false,
};

fn encode_owed(pe: &f32) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Float(pe.to_bits()))].into())
}

fn decode_owed(data: &Compound) -> Result<f32, AttachmentError> {
    match data.get(&"pe".into()) {
        Some(Tag::Float(pe)) => Ok(f32::from_bits(*pe)),
        _ => Err(AttachmentError::Decode),
    }
}

static SENT: LazyLock<Mutex<HashMap<u128, ((i32, bool), bool)>>> = LazyLock::new(Default::default);

/// Each tick: each player's grant, told to their client when it changes or a kick ended their boost.
pub fn server_tick(host: &mut dyn ServerHost) {
    let players = host.players().server_players();
    if let Ok(mut sent) = SENT.lock() {
        sent.retain(|u, _| players.iter().any(|p| p.uuid() == *u));
    }
    for p in players {
        let uuid = p.uuid();
        let grant = GRANT.get_existing(host, Holder::Player(uuid)).ok().flatten().unwrap_or((0, false));
        let entity = p.entity();
        let tags = entity.tags(host).unwrap_or_default();
        let kicked = tags.iter().any(|t| t == KICKED_TAG);
        if kicked {
            let _ = entity.remove_tag(host, KICKED_TAG);
        }
        if !grant.1 && tags.iter().any(|t| t == ASSAULT_TAG) {
            let _ = entity.remove_tag(host, ASSAULT_TAG);
        }
        let creative = matches!(p.game_mode(host), Some(mod_api::GameMode::Creative));
        let was = SENT.lock().ok().and_then(|s| s.get(&uuid).copied());
        if was != Some((grant, creative)) || kicked {
            let pe = u16::try_from(grant.0.max(0)).unwrap_or(u16::MAX).to_le_bytes();
            let bytes = vec![u8::from(grant.1), pe[0], pe[1], u8::from(kicked), u8::from(creative)];
            let _ = p.send_payload(host, &PayloadId(STATE.into()), PayloadBytes(bytes));
            SENT.lock().ok().map(|mut s| s.insert(uuid, (grant, creative)));
        }
    }
}

/// Whether the granting mod has `player` in its own form now (its heart, not theirs, counts).
pub fn granted(host: &mut dyn ServerHost, player: u128) -> bool {
    GRANT.get_existing(host, Holder::Player(player)).ok().flatten().is_some_and(|g| g.1)
}

/// From a boosting client: what its last ticks cost.
pub fn spent(host: &mut dyn ServerHost, player: PlayerRef, bytes: &[u8]) {
    let Some(s) = Spent::decode(bytes) else { return };
    let uuid = player.uuid();
    let on = GRANT.get_existing(host, Holder::Player(uuid)).ok().flatten().is_some_and(|g| g.1);
    if !on {
        return;
    }
    let pe = s.pe();
    if pe > 0.0 {
        let owed = OWED.get_existing(host, Holder::Player(uuid)).ok().flatten().unwrap_or(0.0);
        let _ = OWED.set(host, Holder::Player(uuid), owed + pe);
    }
    let entity = player.entity();
    if s.air > 0 || s.climb > 0 || s.quick > 0 || s.in_assault {
        let _ = entity.reset_fall_distance(host);
    }
    let _ = if s.in_assault { entity.add_tag(host, ASSAULT_TAG) } else { entity.remove_tag(host, ASSAULT_TAG) };
    if s.kick > 0 {
        let _ = entity.add_tag(host, KICK_TAG);
    }
}

#[derive(Default)]
struct Client {
    on: bool,
    pe: f32,
    flight: Flight,
    /// Where the player stood at the end of the last tick, for their speed.
    last_at: Option<[f64; 3]>,
}

/// The local player's velocity now, after this tick's drag and gravity: the game's own if it gives
/// one, else worked out from how far they moved this tick (a single player's game reports none for
/// its own player).
pub(crate) fn local_velocity(host: &dyn ClientHost, last_at: &mut Option<[f64; 3]>) -> [f32; 3] {
    let me = host.local_player().map(|p| p.entity());
    let reported = me.and_then(|m| m.velocity(host)).unwrap_or_default();
    let at = me.and_then(|m| m.position(host));
    let was = std::mem::replace(last_at, at);
    if let (Some(at), Some(was)) = (at, was) {
        note_rise(at[1] - was[1]);
    }
    // Where the player went this tick says how fast they fall; the velocity the game reports for
    // the local player can sit at a small constant and never read as a fall.
    if let (Some(at), Some(was)) = (at, was) {
        let moved = [0, 1, 2].map(|i| at[i] - was[i]);
        // A jump of more than a few blocks is a teleport, not a move.
        if moved.iter().any(|c| c.abs() > 8.0) {
            return [0.0; 3];
        }
        return from_move(moved.map(|c| c as f32));
    }
    reported.map(|c| c as f32)
}

/// How far the local player rose (or fell, below 0) in each of their last two ticks.
static RISES: Mutex<[f64; 2]> = Mutex::new([0.0; 2]);

fn note_rise(dy: f64) {
    if let Ok(mut r) = RISES.lock() {
        *r = [r[1], dy];
    }
}

/// Whether two ticks of rising or falling, one after the other, say a player is off the ground.
fn airborne_by(rises: [f64; 2]) -> bool {
    rises.iter().all(|dy| dy.abs() > 1.0e-4)
}

/// Whether the local player stands on the ground. The game keeps that flag on the server, so a
/// client asking gets no answer; then it is told by how they moved.
pub(crate) fn grounded(host: &dyn ClientHost) -> bool {
    let me = host.local_player().map(|p| p.entity());
    match me.and_then(|m| m.on_ground(host)) {
        Some(on) => on,
        None => !RISES.lock().is_ok_and(|r| airborne_by(*r)),
    }
}

/// The velocity left after a tick in the air that moved the player `m`: drag across, gravity and
/// drag down.
fn from_move(m: [f32; 3]) -> [f32; 3] {
    [m[0] * 0.91, (m[1] - 0.08) * 0.98, m[2] * 0.91]
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

pub fn receive(bytes: &[u8]) {
    let [on, a, b, kicked, ..] = bytes else { return };
    let Ok(mut c) = CLIENT.lock() else { return };
    c.on = *on != 0;
    c.pe = f32::from(u16::from_le_bytes([*a, *b]));
    let creative = bytes.get(4).is_some_and(|b| *b != 0);
    if !c.on {
        c.flight = Flight::default();
        c.flight.creative = creative;
    } else if *kicked != 0 {
        c.flight.end_assault();
    }
    c.flight.creative = creative;
}

/// From the mouse: Alt and a left click kicks an assault boost.
pub fn alt_click(host: &dyn ClientHost, button: i32, pressed: bool, modifiers: u32) -> bool {
    const ALT: u32 = 0x4;
    if button != 0 || !pressed || modifiers & ALT == 0 || host.observed_screen_id().is_some() {
        return false;
    }
    CLIENT.lock().is_ok_and(|mut c| c.on && c.flight.kick())
}

/// Whether the boost is this client's flight now (and Gensokyo's own Caps Lock flight stands aside).
pub fn active() -> bool {
    CLIENT.lock().is_ok_and(|c| c.on)
}

pub fn movement_input(host: &dyn ClientHost, e: &mut mod_api::MovementInputEvent) {
    let Ok(mut c) = CLIENT.lock() else { return };
    if !c.on {
        return;
    }
    let me = host.local_player().map(|p| p.entity());
    let [yaw, pitch] = me.and_then(|m| m.rotation(host)).unwrap_or_default();
    let grounded = grounded(host);
    let way = |plus: bool, minus: bool| i8::from(plus) - i8::from(minus);
    let ask = Ask {
        forward: way(e.forward_key, e.backward_key),
        left: way(e.left_key, e.right_key),
        climb: e.jump,
        grounded,
        yaw,
        pitch,
    };
    let pe = c.pe;
    c.flight.keys(ask, e.sneak, host.is_key_down(CAPS_LOCK), pe);
    e.sprint = false;
    // Shift is the dash here, so Alt crouches, as Shift does on foot.
    e.sneak = grounded && !c.flight.assault && CROUCH.iter().any(|k| host.is_key_down(k));
    if !grounded || c.flight.assault {
        e.forward = 0.0;
        e.strafe = 0.0;
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let (push, spent) = {
        let Ok(mut c) = CLIENT.lock() else { return };
        if !c.on {
            return;
        }
        let pe = c.pe;
        let v = local_velocity(host, &mut c.last_at);
        (c.flight.push(v, pe), c.flight.take_spent())
    };
    if let Some(p) = push {
        host.push_player(p);
    }
    if let Some(s) = spent {
        let _ = host.send_payload_to_server(&PayloadId(SPENT.into()), PayloadBytes(s.encode()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(forward: i8, left: i8, climb: bool) -> Ask {
        Ask { forward, left, climb, grounded: false, yaw: 0.0, pitch: 0.0 }
    }

    #[test]
    fn landing_ends_an_assault_boost() {
        let mut f = Flight::default();
        f.keys(ask(0, 0, false), false, true, 400.0);
        for _ in 0..12 {
            f.keys(ask(0, 0, false), false, true, 400.0);
        }
        assert!(f.assault);
        f.keys(Ask { grounded: true, ..ask(0, 0, false) }, false, true, 400.0);
        assert!(!f.assault, "on the ground the boost and its pose end");
    }

    #[test]
    fn an_assault_side_kick_is_one_short_burst() {
        let mut f = Flight::default();
        f.keys(ask(0, 0, false), false, true, 400.0);
        assert!(f.assault);
        let _ = f.push([0.0; 3], 400.0);
        let mut side = 0.0;
        for t in 0..30 {
            f.keys(ask(0, if t == 0 { -1 } else { 0 }, false), false, true, 400.0);
            side -= f.push([0.0; 3], 400.0).map_or(0.0, |v| v[0]);
        }
        assert!((2.5..4.5).contains(&side), "a short burst sideways: {side}");
    }

    #[test]
    fn falling_or_rising_two_ticks_running_is_off_the_ground() {
        assert!(airborne_by([-0.08, -0.16]), "falling");
        assert!(airborne_by([0.42, 0.33]), "jumping");
        assert!(!airborne_by([0.0, 0.0]), "standing");
        assert!(!airborne_by([0.5, 0.0]), "a step up");
        assert!(!airborne_by([0.0, -0.08]), "only just off an edge");
    }

    #[test]
    fn a_fall_worked_out_from_the_move_reads_as_falling() {
        let v = from_move([0.0, -0.3, 0.0]);
        assert!(v[1] < SLOW_FALL, "falling: {}", v[1]);
        let mut f = Flight::default();
        f.keys(ask(1, 0, false), false, false, 0.0);
        assert!(f.push(v, 0.0).is_some_and(|p| p[1] > 0.0), "WASD in the air slows the fall, even with no PE");
    }

    #[test]
    fn steering_drifts_down_slowly_and_nothing_held_drops_straight() {
        let mut f = Flight::default();
        f.keys(ask(1, 0, false), false, false, 400.0);
        let p = f.push([0.0, -0.6, 0.0], 400.0).unwrap();
        let vy = (-0.6 + p[1] - 0.08) * 0.98;
        assert!((vy - BOOST_FALL).abs() < 1.0e-4, "drifts down: {vy}");
        let vz = p[2] * 0.91;
        assert!((vz - HOVER).abs() < 1.0e-4, "facing south, W goes +z");
        f.keys(ask(0, 0, false), false, false, 400.0);
        let p = f.push([0.3, -0.3, 0.2], 400.0).unwrap();
        assert_eq!(p[1], 0.0, "gravity alone");
        assert!(((0.3 + p[0]) * 0.91).abs() < 1.0e-5 && ((0.2 + p[2]) * 0.91).abs() < 1.0e-5, "no drift");
        assert!(f.take_spent().is_some_and(|s| s.air == 2 && s.climb == 0), "being aloft costs a little");
    }

    #[test]
    fn shift_dashes_and_each_direction_waits() {
        let mut f = Flight::default();
        f.keys(ask(0, 1, false), true, false, 400.0);
        assert!(f.push([0.0; 3], 400.0).unwrap()[0] > 1.0, "A, facing south, is +x");
        f.keys(ask(0, 1, false), false, false, 400.0);
        f.keys(ask(0, 1, false), true, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.quick), Some(1), "the second A waits");
        f.keys(ask(0, -1, false), false, false, 400.0);
        f.keys(ask(0, -1, false), true, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.quick), Some(1), "D is its own");
    }

    #[test]
    fn assault_side_kicks_share_one_recharge_and_never_drift() {
        let mut f = Flight::default();
        f.keys(ask(1, 0, false), false, true, 400.0);
        f.take_spent();
        f.keys(ask(1, 1, false), false, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.side), Some(1), "A kicks");
        let mut held = [0.0; 3];
        for _ in 0..30 {
            held = f.push([0.0; 3], 400.0).unwrap();
        }
        let straight = { let mut g = Flight::default(); g.keys(ask(1, 0, false), false, true, 400.0); g.push([0.0; 3], 400.0).unwrap() };
        assert!((held[0] - straight[0]).abs() < 1.0e-3, "held A adds nothing once the side boost has faded");
        f.keys(ask(1, -1, false), false, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.side), Some(0), "D a tick later waits");
        for _ in 0..SIDE_WAIT {
            f.keys(ask(1, 0, false), false, false, 400.0);
        }
        f.keys(ask(1, -1, false), false, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.side), Some(1), "after the recharge, D kicks");
        assert!((SIDE_PE - QUICK_PE / 2.0).abs() < 1.0e-6);
    }

    #[test]
    fn alt_click_kicks_and_caps_or_space_only_end() {
        let mut c = Flight::default();
        c.keys(ask(1, 0, false), false, true, 400.0);
        c.keys(ask(1, 0, false), false, false, 400.0);
        c.keys(ask(1, 0, false), false, true, 400.0);
        assert!(!c.assault, "Caps Lock again ends it");
        assert_eq!(c.take_spent().map(|s| s.kick), Some(0), "with no kick");
        assert!(!c.kick(), "no kick outside a boost");
        let mut f = Flight::default();
        f.keys(ask(1, 0, false), false, true, 400.0);
        f.keys(ask(1, 0, false), false, false, 400.0);
        assert!(f.kick());
        assert!(!f.assault);
        let s = f.take_spent().unwrap();
        assert_eq!(s.kick, 1, "Alt and a click is the kick");
        assert_eq!(Spent::decode(&s.encode()).map(|d| d.kick), Some(1));
        let carried = f.push([1.0, 0.0, 0.0], 400.0).unwrap();
        assert!(carried[0].abs() < 1.0e-5, "the kick keeps its speed for a while");
        let mut g = Flight::default();
        g.keys(ask(1, 0, false), false, true, 400.0);
        g.keys(ask(1, 0, false), false, false, 400.0);
        g.keys(ask(1, 0, true), false, false, 400.0);
        assert!(!g.assault, "Space ends it");
        assert_eq!(g.take_spent().map(|s| s.kick), Some(0), "with no kick");
    }

    #[test]
    fn creative_boosts_never_wait() {
        let mut f = Flight { creative: true, ..Flight::default() };
        for _ in 0..3 {
            f.keys(ask(0, 1, false), true, false, 400.0);
            f.keys(ask(0, 1, false), false, false, 400.0);
        }
        assert_eq!(f.take_spent().map(|s| s.quick), Some(3));
    }

    #[test]
    fn caps_lock_starts_and_ends_the_assault_boost() {
        let mut f = Flight::default();
        f.keys(ask(1, 0, false), false, true, 400.0);
        assert!(f.assault);
        let mut up = ask(1, 0, false);
        up.pitch = -90.0;
        f.keys(up, false, false, 400.0);
        let p = f.push([0.0; 3], 400.0).unwrap();
        assert!(((p[1] - 0.08) * 0.98 - ASSAULT).abs() < 1.0e-3, "looking up, it goes up");
        f.keys(ask(1, 1, false), false, false, 400.0);
        let s = f.take_spent().unwrap();
        assert!(s.in_assault && s.side == 1 && s.assault >= 2);
        f.keys(ask(1, 0, false), false, true, 400.0);
        assert!(!f.assault);
        f.keys(ask(1, 0, false), false, false, 0.0);
        f.keys(ask(1, 0, false), false, true, 0.0);
        assert!(!f.assault, "no PE, no assault boost");
    }

    #[test]
    fn climbing_from_the_ground_costs_too() {
        let mut f = Flight::default();
        let mut g = ask(0, 0, true);
        g.grounded = true;
        f.keys(g, false, false, 400.0);
        assert_eq!(f.take_spent().map(|s| s.climb), Some(1));
    }

    #[test]
    fn climbing_costs_and_the_ground_is_left_alone() {
        let mut f = Flight::default();
        f.keys(ask(0, 0, true), false, false, 400.0);
        let p = f.push([0.0; 3], 400.0).unwrap();
        assert!(((p[1] - 0.08) * 0.98 - CLIMB).abs() < 1.0e-4);
        assert_eq!(f.take_spent().map(|s| s.climb), Some(1));
        let mut g = ask(1, 0, false);
        g.grounded = true;
        f.keys(g, false, false, 400.0);
        assert_eq!(f.push([0.0; 3], 400.0), None);
        let s = Spent { climb: 20, quick: 1, assault: 20, side: 1, in_assault: true, air: 20, kick: 0 };
        assert_eq!(Spent::decode(&s.encode()), Some(s));
        assert!((s.pe() - (AIR_PE + CLIMB_PE + QUICK_PE + ASSAULT_PE + SIDE_PE)).abs() < 1.0e-5);
    }
}
