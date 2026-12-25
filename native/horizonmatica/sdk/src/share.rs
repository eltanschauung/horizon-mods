//! Sharing a placement: `/hm share <player|all>` sends the selected placement's file and where it
//! stands, through the server, to other players, whose Horizonmatica saves the file (as
//! `shared_<sender>_<name>`) and loads it at the same place. The file goes in pieces small enough
//! for a packet to the server; the server only passes them on.

use mod_api::{ClientHost, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError, PayloadId, ServerHost};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// To the server: a piece, and whom it is for. To a client: a piece and who sent it, or a note.
pub const TO_SERVER: &str = "horizonmatica:share";
pub const TO_CLIENT: &str = "horizonmatica:shared";

/// File bytes in a piece: with its header, well under the 32 KiB a packet to the server may hold.
const PIECE: usize = 28_000;
/// The largest file shared: 4 MiB.
pub const MAX_FILE: usize = 4 << 20;
const MAX_PIECES: u16 = MAX_FILE.div_ceil(PIECE) as u16;
/// Pieces a client sends a tick, and a player may have passed on a second.
const SEND_PER_TICK: usize = 4;
const RELAY_PER_SECOND: u32 = 100;
/// A share not finished this long after its last piece is dropped.
const STALE: Duration = Duration::from_secs(60);

/// What a piece says besides its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    /// The player it is for (`all`: everyone else) on the way to the server; who sent it after.
    pub who: String,
    pub id: u32,
    pub index: u16,
    pub count: u16,
    pub file: String,
    pub origin: [i32; 3],
    pub rotation: String,
    pub mirror: String,
}

struct W(Vec<u8>);
impl W {
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        let s = &s.as_bytes()[..s.len().min(255)];
        self.0.push(s.len() as u8);
        self.0.extend_from_slice(s);
    }
}

struct R<'a>(&'a [u8]);
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn str(&mut self) -> Option<String> {
        let n = usize::from(self.u8()?);
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
}

/// Kind 0: a piece. Kind 1: a note for the chat (to a client only).
pub fn encode_piece(head: &Head, bytes: &[u8]) -> Vec<u8> {
    let mut w = W(vec![0]);
    w.str(&head.who);
    w.u32(head.id);
    w.u16(head.index);
    w.u16(head.count);
    w.str(&head.file);
    for v in head.origin {
        w.u32(v as u32);
    }
    w.str(&head.rotation);
    w.str(&head.mirror);
    w.0.extend_from_slice(bytes);
    w.0
}

pub fn encode_note(text: &str) -> Vec<u8> {
    let mut w = W(vec![1]);
    w.str(text);
    w.0
}

pub enum Message {
    Piece(Head, Vec<u8>),
    Note(String),
}

pub fn decode(bytes: &[u8]) -> Option<Message> {
    let mut r = R(bytes);
    match r.u8()? {
        0 => {
            let who = r.str()?;
            let (id, index, count) = (r.u32()?, r.u16()?, r.u16()?);
            let file = r.str()?;
            let origin = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
            let (rotation, mirror) = (r.str()?, r.str()?);
            let ok = count > 0 && count <= MAX_PIECES && index < count && r.0.len() <= PIECE && !file.is_empty();
            ok.then(|| Message::Piece(Head { who, id, index, count, file, origin, rotation, mirror }, r.0.to_vec()))
        }
        1 => Some(Message::Note(r.str()?)),
        _ => None,
    }
}

/// The pieces of a file, each with its header.
pub fn pieces(head: &Head, file: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if file.is_empty() { vec![&[][..]] } else { file.chunks(PIECE).collect() };
    let count = chunks.len() as u16;
    chunks.iter().enumerate().map(|(i, c)| encode_piece(&Head { index: i as u16, count, ..head.clone() }, c)).collect()
}

/// Where a shared file is saved: its sender and name, in letters a file name takes, with the
/// file's own extension.
pub fn saved_name(from: &str, file: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).take(64).collect()
    };
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let (stem, ext) = base.rsplit_once('.').unwrap_or((base, "litematic"));
    let ext = match ext.to_ascii_lowercase().as_str() {
        e @ ("litematic" | "schem" | "schematic" | "nbt") => e.to_string(),
        _ => "litematic".to_string(),
    };
    format!("shared_{}_{}.{ext}", clean(from), clean(stem))
}

// ---------------------------------------------------------------- client

/// Pieces waiting to go to the server.
static OUTBOX: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// Pieces come in, by sender and share.
struct Incoming {
    head: Head,
    parts: Vec<Option<Vec<u8>>>,
    last: Instant,
}
static INBOX: LazyLock<Mutex<HashMap<(String, u32), Incoming>>> = LazyLock::new(Default::default);

/// A whole file that came, to be saved and loaded on the client's tick.
pub struct Received {
    pub from: String,
    pub file: String,
    pub bytes: Vec<u8>,
    pub origin: [i32; 3],
    pub rotation: String,
    pub mirror: String,
}
static DONE: Mutex<Vec<Received>> = Mutex::new(Vec::new());
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Queues `bytes` (the placement's file) to go to `to`.
pub fn send(to: &str, file: &str, bytes: &[u8], origin: [i32; 3], rotation: &str, mirror: &str) -> Result<usize, String> {
    if bytes.len() > MAX_FILE {
        return Err(format!("{file} is over {} MiB, the most that can be shared", MAX_FILE >> 20));
    }
    let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
    let head = Head { who: to.into(), id, index: 0, count: 0, file: file.into(), origin, rotation: rotation.into(), mirror: mirror.into() };
    let all = pieces(&head, bytes);
    let n = all.len();
    OUTBOX.lock().map_err(|_| "busy")?.extend(all);
    Ok(n)
}

/// Each client tick: a few pieces out; the files that came in, and the notes, for the caller.
pub fn client_tick(host: &mut dyn ClientHost) -> (Vec<Received>, Vec<String>) {
    let out: Vec<Vec<u8>> = OUTBOX.lock().map(|mut o| {
        let n = o.len().min(SEND_PER_TICK);
        o.drain(..n).collect()
    }).unwrap_or_default();
    for piece in out {
        if host.send_payload_to_server(&PayloadId(TO_SERVER.into()), PayloadBytes(piece)).is_err() {
            if let Ok(mut o) = OUTBOX.lock() {
                o.clear();
            }
            return (Vec::new(), vec!["Error: this server can't pass schematics on (it needs Horizonmatica 0.5.0 or later)".into()]);
        }
    }
    if let Ok(mut inbox) = INBOX.lock() {
        inbox.retain(|_, i| i.last.elapsed() < STALE);
    }
    (DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default(), NOTES.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default())
}

fn client_receive(bytes: &[u8]) {
    match decode(bytes) {
        Some(Message::Note(text)) => {
            if let Ok(mut n) = NOTES.lock() {
                n.push(text);
            }
        }
        Some(Message::Piece(head, part)) => {
            let Ok(mut inbox) = INBOX.lock() else { return };
            let key = (head.who.clone(), head.id);
            if !inbox.contains_key(&key) && inbox.len() >= 8 {
                return;
            }
            let i = inbox.entry(key.clone()).or_insert_with(|| Incoming { head: head.clone(), parts: vec![None; usize::from(head.count)], last: Instant::now() });
            if i.head.count != head.count {
                return;
            }
            i.parts[usize::from(head.index)] = Some(part);
            i.last = Instant::now();
            if i.parts.iter().all(Option::is_some) {
                let i = inbox.remove(&key).expect("just found");
                let bytes: Vec<u8> = i.parts.into_iter().flatten().flatten().collect();
                if let Ok(mut d) = DONE.lock() {
                    d.push(Received { from: i.head.who, file: i.head.file, bytes, origin: i.head.origin, rotation: i.head.rotation, mirror: i.head.mirror });
                }
            }
        }
        None => {}
    }
}

// ---------------------------------------------------------------- server

/// Pieces each player passed on this second.
static RELAYED: LazyLock<Mutex<HashMap<u128, (Instant, u32)>>> = LazyLock::new(Default::default);

fn note(host: &mut dyn ServerHost, to: mod_api::PlayerRef, text: &str) {
    let _ = to.send_payload(host, &PayloadId(TO_CLIENT.into()), PayloadBytes(encode_note(text)));
}

fn server_receive(host: &mut dyn ServerHost, sender: mod_api::PlayerRef, bytes: &[u8]) {
    let Some(Message::Piece(head, part)) = decode(bytes) else { return };
    let allowed = RELAYED.lock().is_ok_and(|mut r| {
        let e = r.entry(sender.uuid()).or_insert((Instant::now(), 0));
        if e.0.elapsed() >= Duration::from_secs(1) {
            *e = (Instant::now(), 0);
        }
        e.1 += 1;
        e.1 <= RELAY_PER_SECOND
    });
    if !allowed {
        return;
    }
    let from = sender.name(host).unwrap_or_else(|| "someone".into());
    let targets: Vec<mod_api::PlayerRef> = if head.who.eq_ignore_ascii_case("all") {
        host.players().server_players().into_iter().filter(|p| p.uuid() != sender.uuid()).collect()
    } else {
        host.players().player_by_name(&head.who).into_iter().filter(|p| p.uuid() != sender.uuid()).collect()
    };
    let last = head.index + 1 == head.count;
    if targets.is_empty() {
        if last {
            let who = if head.who.eq_ignore_ascii_case("all") { "nobody else is on".to_string() } else { format!("{} isn't on", head.who) };
            note(host, sender, &format!("Error: {who}, so {} wasn't shared", head.file));
        }
        return;
    }
    let piece = encode_piece(&Head { who: from.clone(), ..head.clone() }, &part);
    let mut names = Vec::new();
    for t in targets {
        if t.send_payload(host, &PayloadId(TO_CLIENT.into()), PayloadBytes(piece.clone())).is_ok() && last {
            names.push(t.name(host).unwrap_or_default());
        }
    }
    if last {
        let line = if names.is_empty() { format!("Error: {} couldn't be passed on", head.file) } else { format!("Shared {} with {}", head.file, names.join(", ")) };
        note(host, sender, &line);
    }
}

pub struct Packet(pub &'static str);

impl IPayloadHandler for Packet {
    fn handle(&self, bytes: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if self.0 == TO_SERVER {
            if let Ok(sender) = context.player()
                && let Ok(host) = context.server_host()
            {
                server_receive(host, sender, &bytes.0);
            }
        } else {
            client_receive(&bytes.0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head() -> Head {
        Head { who: "all".into(), id: 7, index: 0, count: 0, file: "house.litematic".into(), origin: [-5, 64, 1_000_000], rotation: "cw".into(), mirror: "none".into() }
    }

    #[test]
    fn a_file_goes_in_pieces_and_comes_back_whole() {
        let file: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
        let all = pieces(&head(), &file);
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|p| p.len() < 32_000));
        let mut back = Vec::new();
        for p in &all {
            let Some(Message::Piece(h, bytes)) = decode(p) else { panic!("unreadable") };
            assert_eq!((h.count, h.origin, h.file.as_str(), h.rotation.as_str()), (3, [-5, 64, 1_000_000], "house.litematic", "cw"));
            back.extend(bytes);
        }
        assert_eq!(back, file);
        let Some(Message::Note(n)) = decode(&encode_note("hi")) else { panic!() };
        assert_eq!(n, "hi");
        assert!(decode(&[9]).is_none());
        assert!(decode(&all[0][..10]).is_none());
    }

    #[test]
    fn a_shared_file_is_saved_under_a_safe_name() {
        assert_eq!(saved_name("Steve", "big house.litematic"), "shared_Steve_big_house.litematic");
        assert_eq!(saved_name("a", "../../evil.exe"), "shared_a_evil.litematic");
        assert_eq!(saved_name("a", "sub/castle.SCHEM"), "shared_a_castle.schem");
        assert_eq!(saved_name("a", "noext"), "shared_a_noext.litematic");
    }
}
