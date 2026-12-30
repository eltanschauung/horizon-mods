//! What Lunatic's spell screen says of Wriggle's bugs and Reimu's orbs under the spells that turn them
//! off: `thkaguyamod:company`, a compound of two texts, told to the player's own game.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::sdk::SpellHost;
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost, Tag};

type Lines = (String, String);

static COMPANY: AttachmentType<(String, String)> = AttachmentType {
    namespace: "thkaguyamod",
    name: "company",
    default: <(String, String)>::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: true,
};

fn encode((bugs, orbs): &Lines) -> Result<Compound, AttachmentError> {
    Ok([("bugs".into(), Tag::String(bugs.as_str().into())), ("orbs".into(), Tag::String(orbs.as_str().into()))].into())
}

fn decode(data: &Compound) -> Result<Lines, AttachmentError> {
    let text = |key: &str| match data.get(&key.into()) {
        Some(Tag::String(s)) => Ok(s.to_string_lossy()),
        _ => Err(AttachmentError::Decode),
    };
    Ok((text("bugs")?, text("orbs")?))
}

static TOLD: LazyLock<Mutex<HashMap<u128, Lines>>> = LazyLock::new(Default::default);

/// Each server tick, after the bugs and the orbs: sent only when it changes.
pub fn tick(host: &mut dyn ServerHost) {
    let players: Vec<u128> = host.casters().iter().map(|p| p.uuid).collect();
    let now: Vec<(u128, Lines)> = players.iter().map(|id| (*id, (crate::wriggle::about(*id), crate::orbs::about(*id)))).collect();
    let news: Vec<(u128, Lines)> = {
        let Ok(mut told) = TOLD.lock() else { return };
        told.retain(|id, _| players.contains(id));
        now.into_iter().filter(|(id, l)| told.insert(*id, l.clone()).as_ref() != Some(l)).collect()
    };
    for (id, lines) in news {
        let holder = Holder::Player(id);
        // Nothing is kept for those who never had either.
        if lines == Lines::default() && !COMPANY.get_existing(host, holder).is_ok_and(|l| l.is_some()) {
            continue;
        }
        let _ = COMPANY.set(host, holder, lines);
    }
}

pub fn forget() {
    if let Ok(mut t) = TOLD.lock() {
        t.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_back() {
        let lines = ("a\nb".to_owned(), String::new());
        assert_eq!(decode(&encode(&lines).unwrap()).unwrap(), lines);
    }
}
