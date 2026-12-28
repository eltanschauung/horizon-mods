//! Iron Chests' bigger chests, after the Iron Chests mod (its chest textures, GPL-3.0): iron
//! (54 slots), gold (81), diamond, obsidian and netherite (108 each). They are not crafted:
//! a chest upgrade (eight of the tier's material round an Upgraded Kappa Alloy) used on a chest
//! turns it into the next one in place, its items kept. Wood to iron, iron to gold, gold to
//! diamond, diamond to obsidian, and obsidian to netherite. Obsidian and netherite
//! chests stand up to explosions.
//!
//! **Double chests** hold twice a tier's slots and take two upgrades: used on a double chest, or on
//! a single one with room beside it (sneaking keeps it single). Two single metal chests of one tier
//! set side by side, facing the same way, join, as wooden ones do. A double chest is two blocks: the
//! left one ([`Tier::double`]) has all the slots, and the right one ([`Tier::half`]) leads to it.
//! Breaking either takes both, for two single chests and what was in them.
//!
//! A chest's slots are the game's own container, so hoppers, pipes and the Kappa Terminal's
//! cables reach them as any chest.

use mod_api::{
    BlockEntityPart, BlockPart, BlockState, BlockUpdateFlags, Direction, HostTransaction, ITEMS, ItemPlace, ItemResource,
    ItemStack, LevelHost, LevelRef, LevelTicksHost, ModContainer, Screen, ScreenEvent, ServerHost, UpdateShapeEvent,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Iron,
    Gold,
    Diamond,
    Obsidian,
    Netherite,
}

pub const TIERS: [Tier; 5] = [Tier::Iron, Tier::Gold, Tier::Diamond, Tier::Obsidian, Tier::Netherite];

/// The most columns a chest's screen has: a wider one is too wide for a small window.
const MOST_COLUMNS: usize = 24;

/// Which of a chest's blocks a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Single,
    Left,
    Right,
}

/// The tier a chest block is of, and which part.
pub fn part_of(block: &str) -> Option<(Tier, Part)> {
    if !block.starts_with("kappa_tech:") {
        return None;
    }
    TIERS.into_iter().find_map(|t| {
        [(t.block(), Part::Single), (t.double(), Part::Left), (t.half(), Part::Right)]
            .into_iter()
            .find_map(|(b, part)| (b == block).then_some((t, part)))
    })
}

/// The way clockwise of `facing`, where a left half's right half stands; and the other way.
fn right_of(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [1, 0, 0],
        "east" => [0, 0, 1],
        "south" => [-1, 0, 0],
        _ => [0, 0, -1],
    }
}

fn plus(a: [i32; 3], d: [i32; 3], by: i32) -> [i32; 3] {
    [a[0] + d[0] * by, a[1] + d[1] * by, a[2] + d[2] * by]
}

fn facing_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    level.block_property(host, pos, "facing").unwrap_or_else(|| "north".to_owned())
}

/// The block that has the slots of the chest whose block at `pos` is `block`.
pub fn main_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> Option<[i32; 3]> {
    let (tier, part) = part_of(block)?;
    if part != Part::Right {
        return Some(pos);
    }
    let main = plus(pos, right_of(&facing_at(host, level, pos)), -1);
    (crate::block_at(host, level, main).as_deref() == Some(tier.double())).then_some(main)
}

impl Tier {
    pub fn block(self) -> &'static str {
        match self {
            Self::Iron => "kappa_tech:iron_chest",
            Self::Gold => "kappa_tech:gold_chest",
            Self::Diamond => "kappa_tech:diamond_chest",
            Self::Obsidian => "kappa_tech:obsidian_chest",
            Self::Netherite => "kappa_tech:netherite_chest",
        }
    }

    /// The left half of its double chest, which has its slots.
    pub fn double(self) -> &'static str {
        match self {
            Self::Iron => "kappa_tech:double_iron_chest",
            Self::Gold => "kappa_tech:double_gold_chest",
            Self::Diamond => "kappa_tech:double_diamond_chest",
            Self::Obsidian => "kappa_tech:double_obsidian_chest",
            Self::Netherite => "kappa_tech:double_netherite_chest",
        }
    }

    /// The right half of its double chest.
    pub fn half(self) -> &'static str {
        match self {
            Self::Iron => "kappa_tech:double_iron_chest_right",
            Self::Gold => "kappa_tech:double_gold_chest_right",
            Self::Diamond => "kappa_tech:double_diamond_chest_right",
            Self::Obsidian => "kappa_tech:double_obsidian_chest_right",
            Self::Netherite => "kappa_tech:double_netherite_chest_right",
        }
    }

    pub fn of_block(block: &str) -> Option<Self> {
        TIERS.into_iter().find(|t| t.block() == block)
    }

    pub fn slots(self) -> usize {
        match self {
            Self::Iron => 54,
            Self::Gold => 81,
            Self::Diamond | Self::Obsidian | Self::Netherite => 108,
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Iron | Self::Gold => 9,
            Self::Diamond | Self::Obsidian | Self::Netherite => 12,
        }
    }
}

/// A chest upgrade: its item, the chests it upgrades and what they become.
pub struct Upgrade {
    pub item: &'static str,
    pub from: &'static [&'static str],
    pub to: Tier,
}

pub const UPGRADES: [Upgrade; 5] = [
    Upgrade { item: "kappa_tech:wood_to_iron_chest_upgrade", from: &["minecraft:chest"], to: Tier::Iron },
    Upgrade { item: "kappa_tech:iron_to_gold_chest_upgrade", from: &["kappa_tech:iron_chest"], to: Tier::Gold },
    Upgrade { item: "kappa_tech:gold_to_diamond_chest_upgrade", from: &["kappa_tech:gold_chest"], to: Tier::Diamond },
    Upgrade {
        item: "kappa_tech:diamond_to_obsidian_chest_upgrade",
        from: &["kappa_tech:diamond_chest"],
        to: Tier::Obsidian,
    },
    Upgrade {
        item: "kappa_tech:netherite_chest_upgrade",
        from: &["kappa_tech:obsidian_chest"],
        to: Tier::Netherite,
    },
];

pub fn upgrade_of(item: &str) -> Option<&'static Upgrade> {
    UPGRADES.iter().find(|u| u.item == item)
}

/// Every slot, from every face, as a chest's.
pub fn container(tier: Tier, double: bool) -> ModContainer {
    let slots = tier.slots() * if double { 2 } else { 1 };
    let all: Vec<usize> = (0..slots).collect();
    ModContainer {
        slots,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: Some(if double { tier.double() } else { tier.block() }.to_owned()),
    }
}

/// A double chest's right half as an item store: the left block's slots.
pub struct HalfStore(mod_api::Capability<dyn mod_api::ResourceHandler<ItemResource>>);

impl HalfStore {
    pub fn new(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], tier: Tier) -> Option<Self> {
        let main = main_of(host, level, pos, tier.half())?;
        level.capability(host, &ITEMS, main, None).map(Self)
    }
}

impl mod_api::ResourceHandler<ItemResource> for HalfStore {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0.size(host)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.0.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        self.0.capacity(host, index, resource)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.0.is_valid(host, index, resource)
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.0.insert(host, tx, index, resource, amount)
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.0.extract(host, tx, index, resource, amount)
    }
}

/// The chest's screen: its slots in rows of 9 or 12 over the player's inventory, as Iron Chests'. A
/// double chest's has nine rows, as wide as they need.
pub fn screen(tier: Tier, double: bool) -> Screen {
    let slots = tier.slots() * if double { 2 } else { 1 };
    let cols = if double { (slots / 9).min(MOST_COLUMNS) } else { tier.columns() };
    let rows = slots / cols;
    let width = (cols * 18 + 14) as f32;
    let inventory_y = (18 + rows * 18 + 14) as f32;
    Screen {
        width,
        height: inventory_y + 82.0,
        slots: (0..slots).map(|i| Some([8.0 + 18.0 * (i % cols) as f32, 18.0 + 18.0 * (i / cols) as f32])).collect(),
        inventory_y,
        inventory_x: (width - 162.0) / 2.0 + 1.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    }
}

/// A right-click on one of the chests: an upgrade in hand upgrades it, anything else opens it
/// (sneaking with an item in hand places that instead).
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let block = level.block(host, click.pos)?.id(host);
    let held = click.stack.map(|s| s.item().id(host));
    if let Some(upgrade) = held.as_deref().and_then(upgrade_of) {
        if block == "minecraft:chest" || part_of(&block).is_some() {
            if crate::fresh_click(click.player) {
                apply(host, click, upgrade, &block);
            }
            return Some(());
        }
    }
    let (tier, part) = part_of(&block)?;
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        let main = main_of(host, level, click.pos, &block)?;
        let entity = host.block_entity(level, main)?;
        crate::ensure_slots(host, entity, tier.slots() * if part == Part::Single { 1 } else { 2 });
        let _ = player.open_menu(host, entity);
    }
    Some(())
}


/// Upgrades the chest `block` at the click: its items lifted out, the new chest set down facing
/// the same way, the items put back in the same slots. Two upgrades make a double chest.
fn apply(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>, upgrade: &Upgrade, block: &str) {
    let say = |host: &mut dyn ServerHost, line: &str| crate::action_bar(host, click.player, line.to_owned());
    let part = part_of(block);
    let single = part.map_or(block, |(tier, _)| tier.block());
    if !upgrade.from.contains(&single) {
        let from: Vec<&str> = upgrade.from.iter().map(|b| name_of(b)).collect();
        say(host, &format!("This upgrade goes on {}", from.join(" or ")));
        return;
    }
    let Some(player) = host.player(click.player) else { return };
    let Some(level) = player.level(host) else { return };
    let pos = click.pos;
    let facing = facing_at(host, level, pos);
    let right = right_of(&facing);
    // The left block of the double chest this is, if it is one.
    let double = match part {
        Some((_, Part::Left)) => Some(pos),
        Some((_, Part::Right)) => Some(plus(pos, right, -1)),
        Some((_, Part::Single)) => None,
        None => match level.block_property(host, pos, "type").as_deref() {
            Some("left") => Some(pos),
            Some("right") => Some(plus(pos, right, -1)),
            _ => None,
        },
    };
    let creative = player.has_infinite_materials(host) == Some(true);
    let two = creative || held(host, click.player, upgrade.item) >= 2;
    let left = match double {
        Some(_) if !two => {
            say(host, "A double chest takes 2 upgrades");
            return;
        }
        Some(left) => Some(left),
        // A single one becomes double when there are two upgrades and room beside it.
        None if two && player.is_secondary_use_active(host) != Some(true) => {
            let free = |p: [i32; 3]| crate::is_loaded_at(host, level, p) && crate::block_at(host, level, p).as_deref() == Some("minecraft:air");
            if free(plus(pos, right, 1)) {
                Some(pos)
            } else {
                Some(plus(pos, right, -1)).filter(|p| free(*p))
            }
        }
        None => None,
    };
    let old: Vec<[i32; 3]> = if double.is_some() { left.into_iter().collect() } else { vec![pos] };
    let done = match left {
        Some(left) => rebuild(host, level, &old, upgrade.to, &facing, left, true, double.is_none() && left == pos),
        None => rebuild(host, level, &old, upgrade.to, &facing, pos, false, false),
    };
    if let Err(line) = done {
        say(host, line);
        return;
    }
    if left.is_some() {
        take(host, click.player, upgrade.item, 2);
    } else {
        crate::take_from_hand(host, click.player, click.hand);
    }
    crate::sound(host, level, pos, "minecraft:block.smithing_table.use", 0.8, 1.0);
    let name = name_of(upgrade.to.block());
    let name = if left.is_some() { format!("a double {}", name.split_once(' ').map_or(name, |n| n.1)) } else { name.to_owned() };
    say(host, &format!("Upgraded to {name}"));
}

/// How many of `item` `player` carries, in the hands and the inventory.
fn held(host: &mut dyn ServerHost, player: u128, item: &str) -> u32 {
    let stacks: Vec<ItemStack> = places(player).filter_map(|p| p.stack(host)).collect();
    stacks.iter().filter(|s| s.item().id(&*host) == item).map(ItemStack::count).sum()
}

fn places(player: u128) -> impl Iterator<Item = ItemPlace> {
    let off = ItemPlace::PlayerHand { player, hand: mod_api::Hand::Off };
    (0..36).map(move |slot| ItemPlace::PlayerSlot { player, slot }).chain([off])
}

/// Takes `n` of `item` from `player`; creative players keep theirs.
fn take(host: &mut dyn ServerHost, player: u128, item: &str, n: u32) {
    if host.player(player).and_then(|p| p.has_infinite_materials(host)) == Some(true) {
        return;
    }
    let mut left = n;
    for place in places(player) {
        let Some(stack) = place.stack(host).filter(|s| left > 0 && s.item().id(host) == item) else { continue };
        let (resource, some) = (ItemResource::of(&stack), left.min(stack.count()));
        left -= host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, some))).unwrap_or(0).min(left);
    }
}

/// The items of the chests at `old`, one after the other, put in a new chest of `tier` that faces
/// `facing`, its slots' block at `main`: a double one's right half is set down beside it.
/// `right_last` when that half's place is the new one: the last set down tells its neighbours.
#[allow(clippy::too_many_arguments)]
fn rebuild(
    host: &mut dyn ServerHost,
    level: LevelRef,
    old: &[[i32; 3]],
    tier: Tier,
    facing: &str,
    main: [i32; 3],
    double: bool,
    right_last: bool,
) -> Result<(), &'static str> {
    const NOT_HERE: &str = "The chest couldn't be upgraded here";
    let block = if double { tier.double() } else { tier.block() };
    let state = host.block_state_id(&format!("{block}[facing={facing}]")).ok_or(NOT_HERE)?;
    let half = host.block_state_id(&format!("{}[facing={facing}]", tier.half())).ok_or(NOT_HERE)?;
    // The old chests' items, slot by slot, taken out so that replacing them drops none.
    let mut items: Vec<Option<ItemStack>> = Vec::new();
    for pos in old {
        let chest = level.capability(host, &ITEMS, *pos, None).ok_or(NOT_HERE)?;
        for i in 0..chest.size(host) {
            let amount = chest.amount(host, i);
            items.push(chest.resource(host, i).and_then(|r| r.to_stack(amount)));
        }
    }
    let lifted = host
        .transaction(|host, tx| {
            let mut at = 0;
            for pos in old {
                let chest = level.capability(host, &ITEMS, *pos, None).ok_or(())?;
                for i in 0..chest.size(host) {
                    if let Some(Some(stack)) = items.get(at)
                        && chest.extract(host, tx, i, &ItemResource::of(stack), stack.count()) != stack.count()
                    {
                        return Err(());
                    }
                    at += 1;
                }
            }
            Ok(())
        })
        .is_ok();
    if !lifted {
        return Err("The chest's items wouldn't come out");
    }
    // Set down so that no half ever sees the other missing: the first without telling its
    // neighbours, the last telling them.
    let quiet = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE;
    let loud = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let other = plus(main, right_of(facing), 1);
    let placed = if !double {
        level.set_block(host, main, state, loud).unwrap_or(false)
    } else if right_last {
        level.set_block(host, main, state, quiet).unwrap_or(false) && level.set_block(host, other, half, loud).unwrap_or(false)
    } else {
        level.set_block(host, other, half, quiet).unwrap_or(false) && level.set_block(host, main, state, loud).unwrap_or(false)
    };
    // Into the new chest (or, if it wasn't set down, whatever stands there), slot for slot;
    // what doesn't go in is dropped there.
    let mut spilled: Vec<ItemStack> = Vec::new();
    match level.capability(host, &ITEMS, main, None) {
        Some(to) => {
            for (i, stack) in items.into_iter().enumerate() {
                let Some(stack) = stack else { continue };
                let resource = ItemResource::of(&stack);
                let count = stack.count();
                let went = host.transaction(|host, tx| Ok::<_, ()>(to.insert(host, tx, i, &resource, count))).unwrap_or(0);
                let went = if went < count {
                    went + host.transaction(|host, tx| Ok::<_, ()>(to.insert_any(host, tx, &resource, count - went))).unwrap_or(0)
                } else {
                    went
                };
                if let Some(left) = resource.to_stack(count.saturating_sub(went)) {
                    spilled.push(left);
                }
            }
        }
        None => spilled.extend(items.into_iter().flatten()),
    }
    for stack in spilled {
        crate::drop_stack(host, level, main, stack);
    }
    if placed { Ok(()) } else { Err(NOT_HERE) }
}

/// A single metal chest of `tier` set down at `pos`: joined to one of its tier beside it that
/// faces the same way and is single too. Sneaking keeps them apart.
pub fn placed(host: &mut dyn ServerHost, player: u128, level: LevelRef, pos: [i32; 3], tier: Tier) {
    if host.player(player).and_then(|p| p.is_secondary_use_active(host)) == Some(true) {
        return;
    }
    let facing = facing_at(host, level, pos);
    let right = right_of(&facing);
    let same = |p: [i32; 3]| crate::block_at(host, level, p).as_deref() == Some(tier.block()) && facing_at(host, level, p) == facing;
    let left = if same(plus(pos, right, 1)) {
        pos
    } else if same(plus(pos, right, -1)) {
        plus(pos, right, -1)
    } else {
        return;
    };
    let _ = rebuild(host, level, &[left, plus(left, right, 1)], tier, &facing, left, true, left != pos);
}

fn name_of(block: &str) -> &'static str {
    match block {
        "minecraft:chest" => "a wooden chest",
        "kappa_tech:iron_chest" => "an Iron Chest",
        "kappa_tech:gold_chest" => "a Gold Chest",
        "kappa_tech:diamond_chest" => "a Diamond Chest",
        "kappa_tech:obsidian_chest" => "an Obsidian Chest",
        "kappa_tech:netherite_chest" => "a Netherite Chest",
        _ => "a chest",
    }
}

/// Whether a half in the state `me` stays, with `there` its new neighbour on `side`.
fn whole(me: &str, side: Direction, there: &str) -> bool {
    let block = me.split('[').next().unwrap_or(me);
    let Some((tier, part)) = part_of(block) else { return true };
    let facing = |s: &str| ["north", "south", "west", "east"].into_iter().find(|f| s.contains(&format!("facing={f}")));
    let mine = facing(me).unwrap_or("north");
    let (other, by) = match part {
        Part::Single => return true,
        Part::Left => (tier.half(), 1),
        Part::Right => (tier.double(), -1),
    };
    let step = match side {
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
        _ => return true,
    };
    step != plus([0; 3], right_of(mine), by) || (there.split('[').next() == Some(other) && facing(there) == Some(mine))
}

pub struct ChestPart;

#[mod_api::horizon_part]
impl BlockPart for ChestPart {
    /// Either half of a double chest gone takes the other: the left one drops both, and their items.
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let level: &dyn LevelHost = &*level;
        let me = level.state_string(event.state)?;
        let there = level.state_string(event.neighbour).unwrap_or_default();
        if whole(&me, event.direction, &there) { Some(event.state) } else { level.block_state_id("minecraft:air") }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ChestPart {
    fn screen(&self, _: &dyn mod_api::Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        part_of(event.block).map(|(tier, part)| screen(tier, part == Part::Left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_hold_what_iron_chests_hold_and_fit_their_rows() {
        let slots: Vec<usize> = TIERS.iter().map(|t| t.slots()).collect();
        assert_eq!(slots, [54, 81, 108, 108, 108]);
        for t in TIERS {
            assert_eq!(t.slots() % t.columns(), 0);
            assert_eq!(Tier::of_block(t.block()), Some(t));
            // A menu holds at most 256 slots of its own.
            assert!(t.slots() <= 256);
        }
    }

    #[test]
    fn each_upgrade_goes_up_one_tier_from_wood() {
        assert_eq!(upgrade_of("kappa_tech:wood_to_iron_chest_upgrade").map(|u| u.to), Some(Tier::Iron));
        for (i, u) in UPGRADES.iter().enumerate().skip(1) {
            assert!(u.from.contains(&TIERS[i - 1].block()), "{}", u.item);
            assert_eq!(u.to, TIERS[i]);
        }
    }

    #[test]
    fn the_screen_fits_the_inventory_under_the_slots() {
        let s = screen(Tier::Diamond, false);
        assert_eq!(s.width, 230.0);
        assert_eq!(s.slots.len(), 108);
        assert_eq!(s.slots[107], Some([8.0 + 18.0 * 11.0, 18.0 + 18.0 * 8.0]));
        assert_eq!(s.inventory_y, 194.0);
        assert_eq!(s.inventory_x, 35.0);
        assert_eq!(screen(Tier::Iron, false).inventory_x, 8.0);
        // Every double chest shows all its slots, in a menu the game can hold, no taller than nine rows.
        for t in TIERS {
            let s = screen(t, true);
            assert_eq!(s.slots.len(), t.slots() * 2);
            assert!(s.slots.len() <= 256 && s.inventory_y <= 194.0, "{t:?}");
            assert!(s.slots.iter().flatten().all(|p| p[0] + 18.0 <= s.width && p[1] + 18.0 <= s.inventory_y));
        }
    }

    #[test]
    fn a_double_chests_halves_stand_and_fall_together() {
        for (facing, side) in [("north", Direction::East), ("east", Direction::South), ("south", Direction::West), ("west", Direction::North)] {
            let left = format!("{}[facing={facing}]", Tier::Gold.double());
            let right = format!("{}[facing={facing}]", Tier::Gold.half());
            assert!(whole(&left, side, &right) && !whole(&left, side, "minecraft:air") && !whole(&left, side, &left));
            assert!(whole(&left, Direction::Up, "minecraft:air") && whole(Tier::Gold.block(), side, "minecraft:air"));
            let back = crate::pipes::opposite(side);
            assert!(whole(&right, back, &left) && whole(&right, side, "minecraft:air") && !whole(&right, back, "minecraft:air"));
        }
        assert_eq!(part_of("kappa_tech:double_iron_chest_right"), Some((Tier::Iron, Part::Right)));
        assert_eq!(part_of("minecraft:chest"), None);
    }
}
