// Just Enough Items for Horizon: an item with its components as `/give` writes
// it (`minecraft:potion[minecraft:potion_contents={potion:"minecraft:water"}]`),
// the key JEI keeps its ingredients, bookmarks and other mods' stacks under, and
// back to a stack through the game's own SNBT reader (`item_from_snbt`).
use mod_api::{ClientHost, Host, ItemStack, Tag};

/// An NBT value as SNBT, the way `/give` and the game's commands print it.
pub fn snbt(tag: &Tag) -> String {
    let mut out = String::new();
    write(tag, &mut out);
    out
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A compound key that needs no quotes (`StringTag.isAllowedInUnquotedString`).
fn plain_key(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

fn write(tag: &Tag, out: &mut String) {
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push_str(&format!("{v}b")),
        Tag::Short(v) => out.push_str(&format!("{v}s")),
        Tag::Int(v) => out.push_str(&v.to_string()),
        Tag::Long(v) => out.push_str(&format!("{v}L")),
        Tag::Float(bits) => out.push_str(&format!("{:?}f", f32::from_bits(*bits))),
        Tag::Double(bits) => out.push_str(&format!("{:?}d", f64::from_bits(*bits))),
        Tag::String(s) => quote(&s.to_string_lossy(), out),
        Tag::ByteArray(v) => {
            out.push_str("[B;");
            out.push_str(&v.iter().map(|b| format!("{}b", *b as i8)).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        Tag::IntArray(v) => {
            out.push_str("[I;");
            out.push_str(&v.iter().map(i32::to_string).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        Tag::LongArray(v) => {
            out.push_str("[L;");
            out.push_str(&v.iter().map(|n| format!("{n}L")).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        Tag::List(v) => {
            out.push('[');
            for (i, t) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(t, out);
            }
            out.push(']');
        }
        Tag::Compound(c) => {
            out.push('{');
            for (i, (k, v)) in c.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let k = k.to_string_lossy();
                if plain_key(&k) {
                    out.push_str(&k);
                } else {
                    quote(&k, out);
                }
                out.push(':');
                write(v, out);
            }
            out.push('}');
        }
    }
}

/// The stack has no components of its own (the item as it comes).
pub fn is_plain(stack: &ItemStack) -> bool {
    stack.components().is_none_or(|c| c.as_nbt().is_empty())
}

/// The stack's key: its item and components, count and damage aside.
pub fn key_of(host: &dyn Host, stack: &ItemStack) -> String {
    let mut key = stack.item().id(host);
    if let Some(components) = stack.components() {
        let patch = components.as_nbt();
        if !patch.is_empty() {
            let parts: Vec<String> = patch
                .iter()
                .map(|(k, v)| format!("{}={}", k.to_string_lossy(), snbt(v)))
                .collect();
            key.push('[');
            key.push_str(&parts.join(","));
            key.push(']');
        }
    }
    key
}

/// `a,b,c` split at the commas outside brackets, braces and quotes.
fn split_top(s: &str) -> Vec<&str> {
    let (mut depth, mut quote, mut escape, mut start) = (0i32, None::<char>, false, 0);
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '[' | '{' | '(' => depth += 1,
            ']' | '}' | ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// The SNBT the game reads a stack from, for a `/give`-syntax key: its
/// components (a bare name as `minecraft:`), `!removals` left out.
pub fn snbt_of_key(key: &str, count: u32) -> Option<String> {
    let key = key.trim();
    let (item, components) = match key.find('[') {
        Some(i) if key.ends_with(']') => (&key[..i], &key[i + 1..key.len() - 1]),
        Some(_) => return None,
        None => (key, ""),
    };
    if item.is_empty() || item.contains(|c: char| c.is_whitespace() || c == '{') {
        return None;
    }
    let item = if item.contains(':') { item.to_owned() } else { format!("minecraft:{item}") };
    let mut parts = Vec::new();
    for part in split_top(components) {
        let part = part.trim();
        if part.is_empty() || part.starts_with('!') {
            continue;
        }
        let (name, value) = part.split_once('=')?;
        let name = name.trim();
        let name = if name.contains(':') { name.to_owned() } else { format!("minecraft:{name}") };
        parts.push(format!("\"{name}\":{}", value.trim()));
    }
    let mut out = format!("{{id:\"{item}\",count:{}", count.clamp(1, 99));
    if !parts.is_empty() {
        out.push_str(&format!(",components:{{{}}}", parts.join(",")));
    }
    out.push('}');
    Some(out)
}

/// The stack a `/give`-syntax key names, or None when the game can't read it.
pub fn stack_of(host: &dyn ClientHost, key: &str) -> Option<ItemStack> {
    host.item_from_snbt(&snbt_of_key(key, 1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_the_games_snbt() {
        assert_eq!(snbt_of_key("minecraft:stone", 1).unwrap(), "{id:\"minecraft:stone\",count:1}");
        assert_eq!(
            snbt_of_key("minecraft:potion[potion_contents={potion:\"minecraft:water\"}]", 2).unwrap(),
            "{id:\"minecraft:potion\",count:2,components:{\"minecraft:potion_contents\":{potion:\"minecraft:water\"}}}"
        );
        assert_eq!(
            snbt_of_key("minecraft:enchanted_book[minecraft:stored_enchantments={\"minecraft:sharpness\":2},!minecraft:lore]", 1).unwrap(),
            "{id:\"minecraft:enchanted_book\",count:1,components:{\"minecraft:stored_enchantments\":{\"minecraft:sharpness\":2}}}"
        );
        assert!(snbt_of_key("bad[", 1).is_none());
    }

    #[test]
    fn values_print_as_snbt() {
        let mut c = mod_api::Compound::new();
        c.insert("potion".into(), Tag::String("minecraft:water".into()));
        c.insert("minecraft:x".into(), Tag::Byte(1));
        assert_eq!(snbt(&Tag::Compound(c)), "{\"minecraft:x\":1b,potion:\"minecraft:water\"}");
    }
}
