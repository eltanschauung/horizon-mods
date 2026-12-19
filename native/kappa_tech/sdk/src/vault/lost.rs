//! What players leave behind in a vault: the things someone drops dying there are kept in
//! `<world>/kappa_tech/vault_lost/<player>.nbt` until a Vault Rock on an altar brings them back.

use std::path::PathBuf;

use mod_api::{Compound, ItemStack, LevelRef, ServerHost, Tag};

fn path(host: &dyn ServerHost, player: u128) -> Option<PathBuf> {
    Some(crate::folder(host)?.join("vault_lost").join(format!("{player:032x}.nbt")))
}

pub fn has(host: &dyn ServerHost, player: u128) -> bool {
    path(host, player).is_some_and(|p| p.is_file())
}

/// Keeps `stacks` for `player`, with what they lost before: whether they are safely on disk.
pub fn keep(host: &dyn ServerHost, player: u128, stacks: &[ItemStack]) -> bool {
    let Some(path) = path(host, player) else { return false };
    let mut all = match std::fs::read(&path) {
        Ok(bytes) => match decode(&bytes) {
            Some(all) => all,
            None => {
                // A file that no longer reads is put aside, never written over.
                let _ = std::fs::rename(&path, path.with_extension("unread"));
                Vec::new()
            }
        },
        Err(_) => Vec::new(),
    };
    for s in stacks {
        let Some(nbt) = s.to_nbt(host) else { return false };
        all.push(Tag::Compound(nbt));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Written whole beside it, then moved into place: a crash never leaves half a file.
    let new = path.with_extension("new");
    std::fs::write(&new, encode(&all)).is_ok() && std::fs::rename(&new, &path).is_ok()
}

/// Drops all of `player`'s lost things at `pos`. What no longer reads (a mod gone) stays kept.
pub fn bring_back(host: &mut dyn ServerHost, player: u128, level: LevelRef, pos: [i32; 3]) {
    let Some(path) = path(host, player) else { return };
    let Some(all) = std::fs::read(&path).ok().and_then(|b| decode(&b)) else { return };
    let mut stay = Vec::new();
    let mut back = Vec::new();
    for tag in all {
        match &tag {
            Tag::Compound(c) => match ItemStack::from_nbt(host, c) {
                Some(stack) => back.push(stack),
                None => stay.push(tag),
            },
            _ => {}
        }
    }
    let saved = if stay.is_empty() { std::fs::remove_file(&path).is_ok() } else { std::fs::write(&path, encode(&stay)).is_ok() };
    if saved {
        for stack in back {
            crate::drop_stack(host, level, pos, stack);
        }
    }
}

// ---- NBT to bytes and back, for this file alone: a tag is its kind and then its value. ----

fn encode(tags: &[Tag]) -> Vec<u8> {
    let mut out = Vec::new();
    list(tags, &mut out);
    out
}

fn list(tags: &[Tag], out: &mut Vec<u8>) {
    out.extend((tags.len() as u32).to_be_bytes());
    for t in tags {
        put(t, out);
    }
}

fn text(units: &[u16], out: &mut Vec<u8>) {
    out.extend((units.len() as u32).to_be_bytes());
    units.iter().for_each(|u| out.extend(u.to_be_bytes()));
}

fn put(tag: &Tag, out: &mut Vec<u8>) {
    out.push(tag.id());
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.extend(v.to_be_bytes()),
        Tag::Short(v) => out.extend(v.to_be_bytes()),
        Tag::Int(v) => out.extend(v.to_be_bytes()),
        Tag::Long(v) => out.extend(v.to_be_bytes()),
        Tag::Float(v) => out.extend(v.to_be_bytes()),
        Tag::Double(v) => out.extend(v.to_be_bytes()),
        Tag::ByteArray(v) => {
            out.extend((v.len() as u32).to_be_bytes());
            out.extend(v);
        }
        Tag::String(v) => text(&v.0, out),
        Tag::List(v) => list(v, out),
        Tag::Compound(v) => {
            out.extend((v.len() as u32).to_be_bytes());
            for (k, t) in v {
                text(&k.0, out);
                put(t, out);
            }
        }
        Tag::IntArray(v) => {
            out.extend((v.len() as u32).to_be_bytes());
            v.iter().for_each(|i| out.extend(i.to_be_bytes()));
        }
        Tag::LongArray(v) => {
            out.extend((v.len() as u32).to_be_bytes());
            v.iter().for_each(|i| out.extend(i.to_be_bytes()));
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn len(&mut self) -> Option<usize> {
        let n = u32::from_be_bytes(self.take()?) as usize;
        // Each entry takes a byte at least: a bad length can't ask for more than is there.
        (n <= self.0.len()).then_some(n)
    }
    fn text(&mut self) -> Option<String> {
        let n = self.len()?;
        let units: Vec<u16> = (0..n).map(|_| self.take().map(u16::from_be_bytes)).collect::<Option<_>>()?;
        Some(String::from_utf16_lossy(&units))
    }
    fn list(&mut self, depth: u32) -> Option<Vec<Tag>> {
        let n = self.len()?;
        (0..n).map(|_| self.tag(depth)).collect()
    }
    fn tag(&mut self, depth: u32) -> Option<Tag> {
        if depth > 512 {
            return None;
        }
        Some(match self.take::<1>()?[0] {
            0 => Tag::End,
            1 => Tag::Byte(i8::from_be_bytes(self.take()?)),
            2 => Tag::Short(i16::from_be_bytes(self.take()?)),
            3 => Tag::Int(i32::from_be_bytes(self.take()?)),
            4 => Tag::Long(i64::from_be_bytes(self.take()?)),
            5 => Tag::Float(u32::from_be_bytes(self.take()?)),
            6 => Tag::Double(u64::from_be_bytes(self.take()?)),
            7 => {
                let n = self.len()?;
                let (bytes, rest) = self.0.split_at_checked(n)?;
                self.0 = rest;
                Tag::ByteArray(bytes.to_vec())
            }
            8 => Tag::String(self.text()?.as_str().into()),
            9 => Tag::List(self.list(depth + 1)?),
            10 => {
                let n = self.len()?;
                let mut c = Compound::new();
                for _ in 0..n {
                    let key = self.text()?;
                    c.insert(key.as_str().into(), self.tag(depth + 1)?);
                }
                Tag::Compound(c)
            }
            11 => {
                let n = self.len()?;
                Tag::IntArray((0..n).map(|_| self.take().map(i32::from_be_bytes)).collect::<Option<_>>()?)
            }
            12 => {
                let n = self.len()?;
                Tag::LongArray((0..n).map(|_| self.take().map(i64::from_be_bytes)).collect::<Option<_>>()?)
            }
            _ => return None,
        })
    }
}

fn decode(bytes: &[u8]) -> Option<Vec<Tag>> {
    let mut r = Reader(bytes);
    let tags = r.list(0)?;
    r.0.is_empty().then_some(tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_survive_the_file() {
        let mut inner = Compound::new();
        inner.insert("minecraft:damage".into(), Tag::Int(12));
        inner.insert("floats".into(), Tag::List(vec![Tag::Float(1.5f32.to_bits()), Tag::Double(2.5f64.to_bits())]));
        inner.insert("arrays".into(), Tag::List(vec![Tag::IntArray(vec![1, -2]), Tag::LongArray(vec![i64::MIN]), Tag::ByteArray(vec![7, 8])]));
        let mut c = Compound::new();
        c.insert("id".into(), Tag::String("kappa_tech:vault_rock".into()));
        c.insert("count".into(), Tag::Short(3));
        c.insert("flag".into(), Tag::Byte(-1));
        c.insert("long".into(), Tag::Long(1 << 40));
        c.insert("components".into(), Tag::Compound(inner));
        let all = vec![Tag::Compound(c), Tag::Compound(Compound::new()), Tag::End];
        let bytes = encode(&all);
        assert_eq!(decode(&bytes), Some(all));
        // Cut short anywhere, it is refused, never half read.
        assert!((0..bytes.len()).all(|n| decode(&bytes[..n]).is_none()));
    }
}
