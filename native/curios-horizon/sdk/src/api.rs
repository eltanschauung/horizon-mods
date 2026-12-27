//! Public read interface for accessory effects in other native mods.
//! Item eligibility is declared through the standard `curios:<slot>` item tags.

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, Host, ITEM_STACKS,
    ItemResource, ItemStack, PlayerRef, StackList, Tag,
};

/// Stable storage order. Append new slot types here without renumbering existing entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Slot {
    Curio,
    Head,
    Necklace,
    Back,
    Bracelet,
    Ring,
    Belt,
    Feet,
    Charm,
    Heart,
    /// A second Back slot: it takes only `curios:back_2` items, and they go nowhere else.
    Back2,
}

impl Slot {
    pub const ALL: [Self; 11] = [
        Self::Curio,
        Self::Head,
        Self::Necklace,
        Self::Back,
        Self::Bracelet,
        Self::Ring,
        Self::Belt,
        Self::Feet,
        Self::Charm,
        Self::Heart,
        Self::Back2,
    ];

    /// The slot's key in slots.toml.
    pub fn name(self) -> &'static str {
        [
            "curio", "head", "necklace", "back", "bracelet", "ring", "belt", "feet", "charm",
            "heart", "back_2",
        ][self as usize]
    }

    pub fn tag(self) -> &'static str {
        [
            "curios:curio",
            "curios:head",
            "curios:necklace",
            "curios:back",
            "curios:bracelet",
            "curios:ring",
            "curios:belt",
            "curios:feet",
            "curios:charm",
            "curios:heart",
            "curios:back_2",
        ][self as usize]
    }

    pub fn enabled(self, mask: u16) -> bool {
        mask & (1 << self as u8) != 0
    }
}

pub(super) const ALL_SLOTS: u16 = (1 << Slot::ALL.len()) - 1;

/// The slots `enabled` holds. Mods with their own copy of this schema (Lunatic) refuse any
/// greater mask, so the slots added since are kept beside it, in `enabled_more`.
const FIRST_SLOTS: u32 = 9;

fn encode_mask(mask: &u16) -> Result<Compound, AttachmentError> {
    Ok([
        ("enabled".into(), Tag::Int(i32::from(mask & ((1 << FIRST_SLOTS) - 1)))),
        ("enabled_more".into(), Tag::Int(i32::from(mask >> FIRST_SLOTS))),
    ]
    .into())
}

fn decode_mask(data: &Compound) -> Result<u16, AttachmentError> {
    let first = match data.get(&"enabled".into()) {
        Some(Tag::Int(mask)) if (0..1 << FIRST_SLOTS).contains(mask) => *mask as u16,
        _ => return Err(AttachmentError::Decode),
    };
    let all = ALL_SLOTS >> FIRST_SLOTS;
    let more = match data.get(&"enabled_more".into()) {
        Some(Tag::Int(mask)) if (0..=i32::from(all)).contains(mask) => *mask as u16,
        // Saved before there were more slots: they start enabled.
        None => all,
        _ => return Err(AttachmentError::Decode),
    };
    Ok(first | more << FIRST_SLOTS)
}

pub(super) static ENABLED: AttachmentType<u16> = AttachmentType {
    namespace: "curios_horizon",
    name: "enabled",
    default: || ALL_SLOTS,
    codec: Some(AttachmentCodec {
        encode: encode_mask,
        decode: decode_mask,
    }),
    copy_on_death: true,
    sync: true,
};

pub(super) static ACCESSORIES: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "curios_horizon",
    name: "accessories",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: true,
    sync: true,
};

/// The effective server slot mask, or None when no Curios state has arrived.
pub fn enabled_slots(host: &mut dyn Host, player: PlayerRef) -> Option<u16> {
    ENABLED
        .get_existing(host, Holder::Player(player.uuid()))
        .ok()
        .flatten()
}

/// An equipped stack for this player. Disabled slots never contribute effects.
pub fn equipped(host: &mut dyn Host, player: PlayerRef, slot: Slot) -> Option<ItemStack> {
    if !slot.enabled(enabled_slots(host, player)?) {
        return None;
    }
    let holder = Holder::Player(player.uuid());
    if let Ok(Some(stack)) = ACCESSORIES.with_decoded(host, holder, |items| {
        items.map(|items| {
            let (item, count) = items.get(slot as usize)?.as_ref()?;
            item.to_stack(*count)
        })
    }) {
        return stack;
    }
    let items = ACCESSORIES.get_existing(host, holder).ok()??;
    let (item, count) = items.get(slot as usize)?.as_ref()?;
    item.to_stack(*count)
}

pub(super) fn accepts(host: &dyn Host, slot: Slot, stack: &ItemStack) -> bool {
    let contains = |slot: Slot| tagged(host, stack, slot.tag());
    // The second Back slot is its own: what goes there goes nowhere else, and nothing else goes there.
    let second_back = contains(Slot::Back2);
    match slot {
        Slot::Back2 => second_back,
        _ if second_back => false,
        Slot::Curio => Slot::ALL.into_iter().any(contains),
        _ => contains(slot) || contains(Slot::Curio),
    }
}

/// Items tagged `curios:bound` are part of whoever wears them: no one takes them out of their
/// slot, and they stay in it through death. The mod they come from puts them in.
pub fn bound(host: &dyn Host, stack: &ItemStack) -> bool {
    tagged(host, stack, "curios:bound")
}

// Horizon reserves each namespace for one package. Keep the public tags
// and read the pack's additional mappings under Curios Horizon's own ID.
pub(crate) fn tagged(host: &dyn Host, stack: &ItemStack, tag: &str) -> bool {
    let tags = host.tags();
    let matches = |name: &str| {
        let id = mod_api::Identifier::parse(name).expect("valid Curios tag");
        tags.key(&id).and_then(|key| tags.is_in_tag(stack.item(), key)) == Some(true)
    };
    matches(tag) || matches(&tag.replacen("curios:", "curios_horizon:", 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_nine_slots_keep_their_own_mask() {
        for mask in [0, 0b10, 511, 512, ALL_SLOTS, ALL_SLOTS & !0b10] {
            let saved = encode_mask(&mask).unwrap();
            assert!(matches!(saved.get(&"enabled".into()), Some(Tag::Int(m)) if (0..512).contains(m)));
            assert_eq!(decode_mask(&saved).unwrap(), mask);
        }
        let old: Compound = [("enabled".into(), Tag::Int(0b101))].into();
        assert_eq!(decode_mask(&old).unwrap(), 0b101 | 0b11 << 9);
    }

    #[test]
    fn slots_keep_their_order() {
        for (i, slot) in Slot::ALL.into_iter().enumerate() {
            assert_eq!(slot as usize, i);
        }
        assert_eq!(Slot::Charm as u8, 8);
        assert_ne!(Slot::Back2.tag(), Slot::Back.tag(), "the second Back slot keeps its own items");
    }
}
