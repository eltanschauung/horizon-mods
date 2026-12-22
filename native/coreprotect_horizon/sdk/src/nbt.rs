//! Block entity and item data kept in the log as one line of hex: a compact binary of the tag.

use mod_api::{Compound, Tag};

fn put(out: &mut Vec<u8>, tag: &Tag) {
    match tag {
        Tag::End => out.push(0),
        Tag::Byte(v) => {
            out.push(1);
            out.push(*v as u8);
        }
        Tag::Short(v) => {
            out.push(2);
            out.extend(v.to_be_bytes());
        }
        Tag::Int(v) => {
            out.push(3);
            out.extend(v.to_be_bytes());
        }
        Tag::Long(v) => {
            out.push(4);
            out.extend(v.to_be_bytes());
        }
        Tag::Float(v) => {
            out.push(5);
            out.extend(v.to_be_bytes());
        }
        Tag::Double(v) => {
            out.push(6);
            out.extend(v.to_be_bytes());
        }
        Tag::ByteArray(v) => {
            out.push(7);
            out.extend((v.len() as u32).to_be_bytes());
            out.extend(v);
        }
        Tag::String(s) => {
            out.push(8);
            put_units(out, &s.0);
        }
        Tag::List(items) => {
            out.push(9);
            out.extend((items.len() as u32).to_be_bytes());
            for item in items {
                put(out, item);
            }
        }
        Tag::Compound(map) => {
            out.push(10);
            put_compound(out, map);
        }
        Tag::IntArray(v) => {
            out.push(11);
            out.extend((v.len() as u32).to_be_bytes());
            for n in v {
                out.extend(n.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            out.push(12);
            out.extend((v.len() as u32).to_be_bytes());
            for n in v {
                out.extend(n.to_be_bytes());
            }
        }
    }
}

fn put_units(out: &mut Vec<u8>, units: &[u16]) {
    out.extend((units.len() as u32).to_be_bytes());
    for u in units {
        out.extend(u.to_be_bytes());
    }
}

fn put_compound(out: &mut Vec<u8>, map: &Compound) {
    out.extend((map.len() as u32).to_be_bytes());
    for (key, value) in map {
        put_units(out, &key.0);
        put(out, value);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let end = self.at.checked_add(n)?;
        let out = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(out)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn len(&mut self, each: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        // No length can be longer than what is left.
        (n.checked_mul(each)? <= self.bytes.len() - self.at).then_some(n)
    }

    fn units(&mut self) -> Option<Vec<u16>> {
        let n = self.len(2)?;
        let raw = self.take(n * 2)?;
        Some(raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect())
    }

    fn compound(&mut self) -> Option<Compound> {
        let n = self.len(5)?;
        let mut map = Compound::new();
        for _ in 0..n {
            let key = self.units()?;
            let value = self.tag()?;
            let mut name = String::from_utf16_lossy(&key).as_str().into();
            // Keep the exact units, even ones not valid UTF-16.
            set_units(&mut name, key);
            map.insert(name, value);
        }
        Some(map)
    }

    fn tag(&mut self) -> Option<Tag> {
        self.depth += 1;
        if self.depth > 512 {
            return None;
        }
        let kind = *self.take(1)?.first()?;
        let tag = match kind {
            0 => Tag::End,
            1 => Tag::Byte(*self.take(1)?.first()? as i8),
            2 => Tag::Short(i16::from_be_bytes(self.take(2)?.try_into().ok()?)),
            3 => Tag::Int(i32::from_be_bytes(self.take(4)?.try_into().ok()?)),
            4 => Tag::Long(i64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            5 => Tag::Float(u32::from_be_bytes(self.take(4)?.try_into().ok()?)),
            6 => Tag::Double(u64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            7 => {
                let n = self.len(1)?;
                Tag::ByteArray(self.take(n)?.to_vec())
            }
            8 => {
                let units = self.units()?;
                let mut s = String::new().as_str().into();
                set_string_units(&mut s, units);
                Tag::String(s)
            }
            9 => {
                let n = self.len(1)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.tag()?);
                }
                Tag::List(items)
            }
            10 => Tag::Compound(self.compound()?),
            11 => {
                let n = self.len(4)?;
                Tag::IntArray(self.take(n * 4)?.chunks_exact(4).map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect())
            }
            12 => {
                let n = self.len(8)?;
                Tag::LongArray(self.take(n * 8)?.chunks_exact(8).map(|c| i64::from_be_bytes(c.try_into().unwrap_or([0; 8]))).collect())
            }
            _ => return None,
        };
        self.depth -= 1;
        Some(tag)
    }
}

/// The key type of a compound, whatever the API names it.
pub type Key = <Compound as KeyOf>::Key;

pub trait KeyOf {
    type Key;
}

impl<K, V> KeyOf for std::collections::BTreeMap<K, V> {
    type Key = K;
}

fn set_units(key: &mut Key, units: Vec<u16>) {
    key.0 = units;
}

fn set_string_units(s: &mut Key, units: Vec<u16>) {
    s.0 = units;
}

/// A compound as one line of hex.
pub fn encode(map: &Compound) -> String {
    let mut bytes = Vec::new();
    put_compound(&mut bytes, map);
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// A compound back from its hex; None for anything else.
pub fn decode(text: &str) -> Option<Compound> {
    if text.len() % 2 != 0 {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect();
    let bytes = bytes?;
    let mut reader = Reader { bytes: &bytes, at: 0, depth: 0 };
    let map = reader.compound()?;
    (reader.at == bytes.len()).then_some(map)
}

/// A string key of a compound.
pub fn key(name: &str) -> Key {
    name.into()
}

/// A tag's text, if it is a string.
pub fn string(tag: Option<&Tag>) -> Option<String> {
    match tag? {
        Tag::String(s) => Some(String::from_utf16_lossy(&s.0)),
        _ => None,
    }
}

/// A tag's whole number, whatever its width.
pub fn int(tag: Option<&Tag>) -> Option<i64> {
    match tag? {
        Tag::Byte(v) => Some(*v as i64),
        Tag::Short(v) => Some(*v as i64),
        Tag::Int(v) => Some(*v as i64),
        Tag::Long(v) => Some(*v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_comes_back_as_it_went() {
        let mut item = Compound::new();
        item.insert(key("id"), Tag::String("minecraft:diamond".into()));
        item.insert(key("count"), Tag::Int(3));
        item.insert(key("Slot"), Tag::Byte(-2));
        let mut map = Compound::new();
        map.insert(key("Items"), Tag::List(vec![Tag::Compound(item)]));
        map.insert(key("Lock"), Tag::LongArray(vec![1, -1]));
        map.insert(key("bits"), Tag::ByteArray(vec![0, 255]));
        map.insert(key("f"), Tag::Double(1.5f64.to_bits()));
        let text = encode(&map);
        assert_eq!(decode(&text), Some(map));
        assert_eq!(decode(&text[..text.len() - 2]), None);
        assert_eq!(decode("zz"), None);
        assert_eq!(decode("ffffffff"), None);
    }
}
