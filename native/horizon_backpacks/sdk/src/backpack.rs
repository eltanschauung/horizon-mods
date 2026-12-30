//! The Backpack: 54 slots, a double chest's, kept in the item itself (`minecraft:container`).
//! The basic one of Sophisticated Backpacks in what it does, with no upgrade slots; none of that
//! mod's code or art is here.
//!
//! Right-click it in hand to open it, or wear it in one of Curios Horizon's Back slots and open it
//! with a key. A worn one is opened through an invisible stand, as Curios' own menu is: the stand
//! lends the menu the worn item's slots and keeps nothing itself.
//!
//! Lunatic's Letty Whiterock gets a seventh row in any backpack, and a row of her own under it
//! (`pocket.rs`), which the key opens by itself when she wears no backpack.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::pocket;
use mod_api::{
    AttachedItems, AttachmentCodec, AttachmentError, AttachmentType, BlockEntityDrawContext, ClientHost, Compound,
    ENTITY_ITEMS, EntityRef, Hand, Holder, Host, HostSide, ITEM_ITEMS, ITEM_STACKS, InteractionResult, ItemPart,
    ItemPlace, ItemResource, ItemStack, MenuReplace, MenuSlotPlace, PlaceProvider, PlayerRef, Registrar, RemovalReason,
    ResourceHandler, Screen, ServerHost, StackList, Tag, Text, Transaction,
};

pub const BACKPACK: &str = "horizon_backpacks:backpack";
pub const SLOTS: usize = 54;
/// What one can hold: the last row is Letty's to fill, and anyone's to empty.
pub const ROOM: usize = SLOTS + 9;
/// The slots a worn one's stand lends: the backpack's, then her own row's.
const LENT: usize = ROOM + pocket::SLOTS;
/// The menus, by how many slots each has.
const MENUS: [(&str, usize); 4] = [
    (BACKPACK, SLOTS),
    ("horizon_backpacks:backpack_seven_rows", ROOM),
    ("horizon_backpacks:backpack_eight_rows", LENT),
    ("horizon_backpacks:own_row", pocket::SLOTS),
];
/// The key that opens the one on your back. Alice Dolls' storage dolls open with the same key: each
/// mod opens its own.
pub const KEY: (&str, &str, &str) = ("open_backpack", "key.keyboard.b", "key.horizon_backpacks.open_backpack");
/// From a client: the key.
/// The key for Letty's own row, whatever she wears: not set to any at first.
pub const ROW_KEY: (&str, &str, &str) = ("open_own_row", "key.keyboard.unknown", "key.horizon_backpacks.open_own_row");
pub const KEY_PAYLOAD: &str = "horizon_backpacks:open_backpack";
/// To every client: who wears a backpack.
pub const WORN_PAYLOAD: &str = "horizon_backpacks:worn";
pub const STAND_TAG: &str = "horizon_backpacks_menu";
const PLACES: &str = "horizon_backpacks:worn";

// ---- Curios Horizon's slots (its `api.rs`, whose attachments these are) ----

const ALL_SLOTS: u16 = (1 << 11) - 1;
const FIRST_SLOTS: u32 = 9;
/// `Slot::Back` and `Slot::Back2`.
const BACK: [usize; 2] = [3, 10];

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
        None => all,
        _ => return Err(AttachmentError::Decode),
    };
    Ok(first | more << FIRST_SLOTS)
}

static ENABLED: AttachmentType<u16> = AttachmentType {
    namespace: "curios_horizon",
    name: "enabled",
    default: || ALL_SLOTS,
    codec: Some(AttachmentCodec { encode: encode_mask, decode: decode_mask }),
    copy_on_death: true,
    sync: true,
};

static ACCESSORIES: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "curios_horizon",
    name: "accessories",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: true,
    sync: true,
};

/// What `player` wears on their back: each enabled Back slot with something in it, and its item.
fn on_back(host: &mut dyn ServerHost, player: u128) -> Vec<(usize, String)> {
    let holder = Holder::Player(player);
    let Ok(Some(enabled)) = ENABLED.get_existing(host, holder) else { return Vec::new() };
    let Ok(Some(items)) = ACCESSORIES.get_existing(host, holder) else { return Vec::new() };
    BACK.into_iter()
        .filter(|slot| enabled & (1 << slot) != 0)
        .filter_map(|slot| Some((slot, items.get(slot)?.as_ref()?.0.item().id(host))))
        .collect()
}

/// The tag Alice Dolls gives a player with a doll on their back that has a menu of her own.
const DOLL_MENU_TAG: &str = "alice_dolls.back_menu";

/// Whether a worn doll has a menu the key opens.
fn doll_opens(worn: &[(usize, String)], tagged: bool) -> bool {
    worn.iter().any(|(_, item)| {
        matches!(item.as_str(), "alice_dolls:russia_doll" | "alice_dolls:moscow_doll") || (tagged && item.starts_with("alice_dolls:"))
    })
}

/// The worn backpack the key opens. Beside a doll with a menu of her own the plain press is hers
/// (Alice Dolls opens it), and sneaking opens the backpack; `asked`, a button for it was pressed.
fn opened(worn: &[(usize, String)], tagged: bool, sneaking: bool, asked: bool) -> Option<&(usize, String)> {
    if doll_opens(worn, tagged) && !sneaking && !asked {
        return None;
    }
    worn.iter().find(|(_, item)| item == BACKPACK)
}

/// Where a worn backpack is drawn: alone in the middle of the back. With an Alice doll on the back
/// it is not drawn at all, and her case keeps its place.
fn place_on_back(worn: &[(usize, String)]) -> Option<(u8, u8)> {
    if worn.iter().any(|(_, item)| item.starts_with("alice_dolls:")) {
        return None;
    }
    worn.iter().any(|(_, item)| item == BACKPACK).then_some((0, 1))
}

// ---- The slots of a worn one ----

/// A worn item as a place of the game's: `key` is an index into [`OPEN`]'s sessions.
struct WornPlaces;

fn slot_of(key: u64) -> Option<(u128, usize)> {
    OPEN.lock().ok()?.iter().find(|(_, s)| s.key == key).and_then(|(player, s)| Some((*player, s.slot?)))
}

fn accessories(player: u128) -> Option<AttachedItems> {
    AttachedItems::new(&ACCESSORIES, Holder::Player(player), ALL_SLOTS.count_ones() as usize, 1, |_| true)
}

impl PlaceProvider for WornPlaces {
    fn stack(&self, host: &mut dyn ServerHost, key: u64) -> Option<ItemStack> {
        let (player, slot) = slot_of(key)?;
        let items = ACCESSORIES.get_existing(host, Holder::Player(player)).ok()??;
        let (item, count) = items.get(slot)?.as_ref()?;
        item.to_stack(*count)
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, key: u64, resource: &ItemResource, amount: u32) -> u32 {
        let Some((player, slot)) = slot_of(key) else { return 0 };
        accessories(player).map_or(0, |a| a.insert(host, tx, slot, resource, amount))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, key: u64, resource: &ItemResource, amount: u32) -> u32 {
        let Some((player, slot)) = slot_of(key) else { return 0 };
        accessories(player).map_or(0, |a| a.extract(host, tx, slot, resource, amount))
    }
}

/// The slots inside the backpack worn at `key`, asked of the game each time, and then the wearer's
/// own row.
struct WornItems {
    key: u64,
    player: u128,
}

impl WornItems {
    fn inside(&self, host: &mut dyn ServerHost) -> Option<mod_api::Capability<dyn ResourceHandler<ItemResource>>> {
        let place = ItemPlace::Mod { provider: PLACES, key: self.key };
        if place.stack(host)?.item().id(host) != BACKPACK {
            return None;
        }
        place.capability(host, &ITEM_ITEMS)
    }
    /// The slot's place in the wearer's own row, if it is one of those.
    fn own(&self, index: usize) -> Option<(AttachedItems, usize)> {
        Some((pocket::items(self.player)?, index.checked_sub(ROOM)?))
    }
}

impl ResourceHandler<ItemResource> for WornItems {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        LENT
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        if let Some((row, i)) = self.own(index) {
            return row.resource(host, i);
        }
        self.inside(host)?.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if let Some((row, i)) = self.own(index) {
            return row.amount(host, i);
        }
        self.inside(host).map_or(0, |i| i.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if let Some((row, i)) = self.own(index) {
            return row.capacity(host, i, resource);
        }
        self.inside(host).map_or(0, |i| i.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        if let Some((row, i)) = self.own(index) {
            return row.is_valid(host, i, resource);
        }
        resource.item().id(host) != BACKPACK && self.inside(host).is_some_and(|i| i.is_valid(host, index, resource))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if let Some((row, i)) = self.own(index) {
            return row.insert(host, tx, i, resource, amount);
        }
        if resource.item().id(host) == BACKPACK {
            return 0;
        }
        self.inside(host).map_or(0, |i| i.insert(host, tx, index, resource, amount))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if let Some((row, i)) = self.own(index) {
            return row.extract(host, tx, i, resource, amount);
        }
        self.inside(host).map_or(0, |i| i.extract(host, tx, index, resource, amount))
    }
}

// ---- Opening ----

#[derive(Clone, Copy)]
struct Session {
    key: u64,
    /// The Back slot of the backpack; none for her own row alone.
    slot: Option<usize>,
    stand: EntityRef,
    window: i32,
}

/// What a press asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Key,
    /// A button for the backpack: never the doll beside it.
    Button,
    /// Letty's own row.
    Row,
}

impl Asked {
    pub fn read(bytes: &[u8]) -> Asked {
        match bytes.first() {
            Some(1) => Asked::Button,
            Some(2) => Asked::Row,
            _ => Asked::Key,
        }
    }
}

/// The worn backpacks open now, by player.
static OPEN: LazyLock<Mutex<HashMap<u128, Session>>> = LazyLock::new(Default::default);
static KEYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Players who pressed the key, for their own next tick, when their level is in place.
static ASKED: Mutex<Vec<(u128, Asked)>> = Mutex::new(Vec::new());

pub fn register(r: &mut dyn Registrar) {
    let item = r.item_key(BACKPACK);
    r.item_container(&item, |_: &dyn Host| Some(ROOM as u32));
    r.item_part(item, BackpackPart);
    r.place_provider(PLACES, std::sync::Arc::new(WornPlaces));
    r.entity_capability_before_game(&ENTITY_ITEMS, "minecraft:armor_stand", |_, stand, ()| {
        let (player, key) = OPEN.lock().ok()?.iter().find(|(_, s)| s.stand == stand).map(|(p, s)| (*p, s.key))?;
        Some(Box::new(WornItems { key, player }) as Box<dyn ResourceHandler<ItemResource>>)
    });
    for (id, key, label) in [KEY, ROW_KEY] {
        r.register_key_mapping(
            mod_api::KeyRegistration::new(id, key).label(label).context(mod_api::KeyConflictContext::InGame),
        );
    }
}

/// The menu's screen: a chest's, with as many rows as it has.
pub fn screen(menu: &str) -> Option<Screen> {
    let slots = MENUS.iter().find(|(id, _)| *id == menu)?.1;
    let rows = (slots / 9) as f32 * 18.0;
    Some(Screen {
        width: 176.0,
        height: 114.0 + rows,
        slots: (0..slots).map(|i| Some([8.0 + 18.0 * (i % 9) as f32, 18.0 + 18.0 * (i / 9) as f32])).collect(),
        inventory_y: 32.0 + rows,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    })
}

/// Whether anything is in the last row, by the item's own `minecraft:container`.
fn last_row_used(container: Option<&Tag>) -> bool {
    let Some(Tag::List(cells)) = container else { return false };
    cells.iter().any(|cell| match cell.get("slot") {
        Some(Tag::Int(n)) => *n >= SLOTS as i32,
        Some(Tag::Short(n)) => i32::from(*n) >= SLOTS as i32,
        Some(Tag::Byte(n)) => i32::from(*n) >= SLOTS as i32,
        _ => false,
    })
}

/// How many of a backpack's slots `player` sees.
fn seen(host: &dyn ServerHost, player: PlayerRef, stack: &ItemStack) -> usize {
    let used = stack.components().is_some_and(|c| last_row_used(c.as_nbt().get(&"minecraft:container".into())));
    if used || pocket::is_letty(host, player) { ROOM } else { SLOTS }
}

/// Opens the menu with `slots` slots.
fn open(host: &mut dyn ServerHost, player: PlayerRef, title: Text, slots: usize) -> Option<i32> {
    let id = MENUS.iter().find(|(_, n)| *n == slots)?.0;
    let menu = host.menu_keys().into_iter().find(|key| key.id(host) == id)?;
    player.open_mod_menu(host, menu, title, Vec::new(), None, MenuReplace::CloseFirst).ok()?
}

/// A named backpack's name, or what it is.
fn title(stack: &ItemStack) -> Text {
    match stack.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_name".into()).cloned()) {
        Some(Tag::String(name)) => Text::literal(name.to_string().unwrap_or_default()),
        _ => Text::literal("Backpack"),
    }
}

struct BackpackPart;

impl ItemPart for BackpackPart {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[
            Some(mod_api::HookId::UseItem),
            Some(mod_api::HookId::CanFitInsideContainerItems),
            Some(mod_api::HookId::Tooltip),
        ]
    }
    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        if crate::fresh_click(event.player)
            && let Some(player) = host.player(event.player)
        {
            ask_held(player.uuid(), event.hand);
        }
        Some(InteractionResult::SuccessServer)
    }
    /// No backpack goes in a backpack, nor in a shulker box: as shulker boxes don't.
    fn can_fit_inside_container_items(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::CanFitInsideContainerItemsEvent<'_>) {
        event.fits = false;
    }
    fn tooltip(&self, _: &dyn ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let line = "§754 slots (63 for Letty). Right-click to open it, or wear it on your back and press the key for it (B)";
        event.lines.push((Text::literal(line), u32::MAX));
    }
}

pub fn ask(player: u128, what: Asked) {
    if let Ok(mut asked) = ASKED.lock()
        && asked.len() < 64
        && asked.iter().all(|(p, _)| *p != player)
    {
        asked.push((player, what));
    }
}

/// Who clicked with a backpack in which hand.
static ASKED_HELD: Mutex<Vec<(u128, Hand)>> = Mutex::new(Vec::new());

fn ask_held(player: u128, hand: Hand) {
    if let Ok(mut asked) = ASKED_HELD.lock()
        && asked.iter().all(|(p, _)| *p != player)
    {
        asked.push((player, hand));
    }
}

/// Whether `player` is in the level that just ticked; None once they are gone.
fn ticked(host: &dyn ServerHost, uuid: u128) -> Option<(PlayerRef, bool)> {
    let player = host.player(uuid)?;
    let here = player.level(host).is_some_and(|level| level.dimension_id() == host.dimension());
    Some((player, here))
}

/// After a level's tick: opens the backpacks its players asked for, in hand or on their back. Not
/// in the click or the player's own tick: the player's state is in place of the game's then, and
/// the game backs no menu's slots.
pub fn level_tick(host: &mut dyn ServerHost) {
    let held = ASKED_HELD.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for (uuid, hand) in held {
        match ticked(host, uuid) {
            Some((player, true)) => open_held(host, player, hand),
            Some((_, false)) => ask_held(uuid, hand),
            None => {}
        }
    }
    let worn = ASKED.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for (uuid, what) in worn {
        match ticked(host, uuid) {
            Some((player, true)) => {
                let _ = open_worn(host, player, what);
            }
            Some((_, false)) => ask(uuid, what),
            None => {}
        }
    }
}

fn open_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let uuid = player.uuid();
    let Some(stack) = (ItemPlace::PlayerHand { player: uuid, hand }).stack(host) else { return };
    if stack.item().id(host) != BACKPACK {
        return;
    }
    let slots = seen(host, player, &stack);
    if let Some(window) = open(host, player, title(&stack), slots) {
        let places: Vec<_> = (0..slots).map(|slot| MenuSlotPlace::HeldItem { hand, slot }).collect();
        crate::throw::backed(uuid, window, places.clone());
        if player.back_mod_menu_slots(host, window, places).is_err() {
            host.close_menu(uuid);
        }
    }
}

fn open_worn(host: &mut dyn ServerHost, player: PlayerRef, what: Asked) -> Option<()> {
    let uuid = player.uuid();
    let shown = OPEN.lock().ok()?.get(&uuid).map(|s| s.window);
    if shown.is_some_and(|window| host.menu(uuid, window).is_some()) {
        return None;
    }
    close(host, uuid, None);
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    let worn = on_back(host, uuid);
    let tagged = player.entity().tags(host).is_some_and(|t| t.iter().any(|t| t == DOLL_MENU_TAG));
    let slot = match what {
        Asked::Row => None,
        _ => opened(&worn, tagged, sneaking, what == Asked::Button).map(|(slot, _)| *slot),
    };
    let row = pocket::has(host, player);
    // The key is a worn doll's when she has a menu: she opens it herself.
    if slot.is_none() && !(row && (what == Asked::Row || !doll_opens(&worn, tagged))) {
        return None;
    }
    let (title, inside) = match slot {
        Some(slot) => {
            let items = ACCESSORIES.get_existing(host, Holder::Player(uuid)).ok()??;
            let stack = items.get(slot)?.as_ref()?.0.as_stack().clone();
            (title(&stack), seen(host, player, &stack))
        }
        None => (Text::literal("Extra Row"), 0),
    };
    // The backpack's rows, and her own under them.
    let lent: Vec<usize> = (0..inside).chain(if row { ROOM..LENT } else { 0..0 }).collect();
    let dimension = player.level(host)?.dimension_id().to_owned();
    let at = player.entity().position(host)?;
    let nbt: Compound = [
        ("Invisible".into(), Tag::Byte(1)),
        ("Marker".into(), Tag::Byte(1)),
        ("NoGravity".into(), Tag::Byte(1)),
        ("Invulnerable".into(), Tag::Byte(1)),
        ("Silent".into(), Tag::Byte(1)),
        ("Tags".into(), Tag::List(vec![Tag::String(STAND_TAG.into())])),
    ]
    .into();
    let stand = host.summon(&dimension, "minecraft:armor_stand", at, nbt)?;
    let stand = host.entity(stand)?;
    let Some(window) = open(host, player, title, lent.len()) else {
        stand.remove(host, RemovalReason::Discarded);
        return None;
    };
    let key = KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    OPEN.lock().ok()?.insert(uuid, Session { key, slot, stand, window });
    let places: Vec<_> = lent.into_iter().map(|slot| MenuSlotPlace::EntityItems { entity: stand, slot }).collect();
    crate::throw::backed(uuid, window, places.clone());
    if player.back_mod_menu_slots(host, window, places).is_err() {
        host.close_menu(uuid);
        close(host, uuid, Some(window));
    }
    Some(())
}

/// The session of `uuid` over (that of `window`, if given), and its stand gone.
fn close(host: &mut dyn ServerHost, uuid: u128, window: Option<i32>) {
    let stand = {
        let Ok(mut open) = OPEN.lock() else { return };
        if open.get(&uuid).is_none_or(|s| window.is_some_and(|w| s.window != w)) {
            return;
        }
        open.remove(&uuid).map(|s| s.stand)
    };
    if let Some(stand) = stand {
        stand.remove(host, RemovalReason::Discarded);
    }
}

pub fn menu_closed(host: &mut dyn ServerHost, event: &mod_api::MenuClosedEvent) {
    close(host, event.uuid, Some(event.window));
}

/// What each client was last told of who wears a backpack.
static SENT: LazyLock<Mutex<HashMap<u128, Vec<u8>>>> = LazyLock::new(Default::default);

/// Each server tick: a worn backpack taken off while open closes, and clients hear who wears one.
pub fn tick(host: &mut dyn ServerHost, tick: u64) {
    let open: Vec<(u128, Session)> = OPEN.lock().map(|o| o.iter().map(|(p, s)| (*p, *s)).collect()).unwrap_or_default();
    for (player, session) in open {
        // A closed menu is `menu_closed`'s: outside the player's level the game answers for no menu.
        let Some(open) = session.slot else { continue };
        if !on_back(host, player).iter().any(|(slot, item)| *slot == open && item == BACKPACK) {
            host.close_menu(player);
            close(host, player, Some(session.window));
        }
    }
    if tick % 10 != 0 {
        return;
    }
    let players: Vec<PlayerRef> = host.players().server_players().into_iter().collect();
    let mut worn: Vec<Worn> = Vec::new();
    for player in &players {
        let Some((i, many)) = place_on_back(&on_back(host, player.uuid())) else { continue };
        let hidden = player.game_mode(host) == Some(mod_api::GameMode::Spectator)
            || host.living(player.entity()).is_some_and(|l| {
                host.effect_key("minecraft:invisibility").is_some_and(|k| l.effect(host, k).is_some())
            });
        if !hidden && let Some(name) = player.name(host) {
            worn.push((name, i, many));
        }
    }
    worn.sort();
    let bytes = encode(&worn);
    if let Ok(mut sent) = SENT.lock() {
        sent.retain(|uuid, _| players.iter().any(|p| p.uuid() == *uuid));
    }
    for player in players {
        let uuid = player.uuid();
        // Nothing to say to one who was never told of any.
        let told = SENT.lock().ok().and_then(|s| s.get(&uuid).cloned()).unwrap_or_default();
        if told != bytes {
            let _ = player.send_payload(host, &mod_api::PayloadId(WORN_PAYLOAD.into()), mod_api::PayloadBytes(bytes.clone()));
            SENT.lock().ok().map(|mut s| s.insert(uuid, bytes.clone()));
        }
    }
}

// ---- The client ----

/// A player's name, and which of how many things on their back the backpack is.
type Worn = (String, u8, u8);

fn encode(worn: &[Worn]) -> Vec<u8> {
    worn.iter().map(|(name, i, many)| format!("{i}{many}{name}\n")).collect::<String>().into_bytes()
}

fn decode(bytes: &[u8]) -> Option<Vec<Worn>> {
    let digit = |b: u8| b.is_ascii_digit().then(|| b - b'0');
    std::str::from_utf8(bytes)
        .ok()?
        .lines()
        .take(4096)
        .map(|line| {
            let (at, name) = line.split_at_checked(2)?;
            Some((name.to_owned(), digit(at.as_bytes()[0])?, digit(at.as_bytes()[1])?))
        })
        .collect()
}

static CLIENT_WORN: LazyLock<Mutex<HashMap<String, (u8, u8)>>> = LazyLock::new(Default::default);

pub fn receive_worn(bytes: &[u8]) {
    if let Some(worn) = decode(bytes)
        && let Ok(mut c) = CLIENT_WORN.lock()
    {
        *c = worn.into_iter().map(|(name, i, many)| (name, (i, many))).collect();
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if host.consume_click("horizon_backpacks", KEY.0) {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(KEY_PAYLOAD.into()), mod_api::PayloadBytes(Vec::new()));
    }
    if host.consume_click("horizon_backpacks", ROW_KEY.0) {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(KEY_PAYLOAD.into()), mod_api::PayloadBytes(vec![2]));
    }
}

/// The boxes of a worn backpack, in pixels: x across, y up from the bag's bottom, z out from the
/// back; and what each is made of. The item's model (`assets/horizon_backpacks/models/item/backpack.json`) is the same boxes.
const BOXES: [([f32; 3], [f32; 3], &str); 4] = [
    ([-4.0, 0.0, 0.0], [4.0, 8.0, 4.0], "block/brown_wool"),
    ([-4.5, 6.5, -0.2], [4.5, 10.0, 4.5], "block/brown_terracotta"),
    ([-3.0, 0.5, 4.0], [3.0, 4.5, 6.0], "block/brown_terracotta"),
    ([-1.0, 5.5, 4.0], [1.0, 7.5, 5.0], "block/gold_block"),
];

/// The backpack `event`'s player wears, on their back.
pub fn draw_worn(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderPlayerPostEvent<'_>) {
    let Some((i, many)) = CLIENT_WORN.lock().ok().and_then(|w| w.get(event.who.name).copied()) else { return };
    let body = event.parts.and_then(|p| p.get(mod_api::HumanoidPart::Body)).map(|p| p.pose);
    let many = many.max(1);
    let side = (f32::from(i) - f32::from(many - 1) / 2.0) * 0.42;
    let size = if many > 1 { 0.75 } else { 1.0 };
    let grown = host
        .entity(event.player.id)
        .and_then(|e| e.bounding_box(host))
        .map(|[lo, hi]| ((hi[0] - lo[0]) / 0.6) as f32)
        .filter(|s| s.is_finite())
        .map_or(1.0, |s| s.clamp(0.05, 16.0));
    let draw: &mut dyn BlockEntityDrawContext = &mut *event.draw;
    draw.push();
    // As big as the player: a smaller one carries a smaller backpack.
    draw.scale([grown; 3]);
    // `AvatarRenderer.scale`: a player's model is drawn a little smaller than life.
    draw.scale([0.9375; 3]);
    if let Some(pose) = body {
        // The body turns about its own top, 24 pixels up, z then y then x, its y and z the other way.
        draw.translate([pose.x / 16.0, -pose.y / 16.0, -pose.z / 16.0]);
        let neck = [0.0, 1.5, 0.0];
        draw.rotate_about([0.0, 0.0, 1.0], -pose.z_rot.to_degrees(), neck);
        draw.rotate_about([0.0, 1.0, 0.0], -pose.y_rot.to_degrees(), neck);
        draw.rotate_about([1.0, 0.0, 0.0], pose.x_rot.to_degrees(), neck);
    }
    // The back is 2 pixels behind the middle; a chestplate stands a pixel off it.
    draw.translate([side, 13.0 / 16.0, -3.0 / 16.0]);
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
    draw.scale([size; 3]);
    for (from, to, sprite) in BOXES {
        draw.cube(from, to, [Some(mod_api::CubeFace::new(sprite)); 6], 0xFF_FFFF);
    }
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worn(items: &[&str]) -> Vec<(usize, String)> {
        BACK.into_iter().zip(items).map(|(slot, item)| (slot, (*item).to_owned())).collect()
    }

    #[test]
    fn it_holds_a_double_chest_and_its_screen_shows_it() {
        let screen = screen(BACKPACK).unwrap();
        assert_eq!(screen.slots.len(), SLOTS);
        assert_eq!(SLOTS, 6 * 9);
        assert!(super::screen("minecraft:chest").is_none());
    }

    #[test]
    fn every_menu_has_a_screen_with_its_rows() {
        for (id, slots) in MENUS {
            let screen = super::screen(id).unwrap();
            assert_eq!(screen.slots.len(), slots);
            let last = screen.slots.last().unwrap().unwrap();
            assert_eq!(screen.inventory_y - last[1], 32.0, "{id}");
            assert_eq!(screen.height - screen.inventory_y, 82.0);
        }
        assert_eq!(super::screen(BACKPACK).unwrap().height, 222.0);
        for (json, slots) in [
            (include_str!("../data/horizon_backpacks/horizon/menu/backpack.json"), 54),
            (include_str!("../data/horizon_backpacks/horizon/menu/backpack_seven_rows.json"), 63),
            (include_str!("../data/horizon_backpacks/horizon/menu/backpack_eight_rows.json"), 72),
            (include_str!("../data/horizon_backpacks/horizon/menu/own_row.json"), 9),
        ] {
            assert!(json.contains(&format!("\"slots\": {slots}")));
        }
    }

    #[test]
    fn a_last_row_with_something_in_it_is_seen_by_anyone() {
        let cell = |slot: i32| Tag::Compound([("slot".into(), Tag::Int(slot))].into());
        assert!(!last_row_used(None));
        assert!(!last_row_used(Some(&Tag::List(vec![cell(0), cell(53)]))));
        assert!(last_row_used(Some(&Tag::List(vec![cell(3), cell(54)]))));
    }

    #[test]
    fn the_key_bytes_read_as_before() {
        assert_eq!(Asked::read(&[]), Asked::Key);
        assert_eq!(Asked::read(&[1]), Asked::Button);
        assert_eq!(Asked::read(&[2]), Asked::Row);
    }

    #[test]
    fn a_dolls_menu_comes_first_and_sneaking_opens_the_backpack() {
        let both = worn(&[BACKPACK, "alice_dolls:moscow_doll"]);
        assert!(opened(&both, false, false, false).is_none(), "the doll's own menu comes first");
        assert_eq!(opened(&both, false, true, false).unwrap().1, BACKPACK);
        assert_eq!(opened(&both, false, false, true).unwrap().1, BACKPACK);
        // Any doll Alice Dolls says has a menu.
        let satori = worn(&["alice_dolls:satori_doll", BACKPACK]);
        assert!(opened(&satori, true, false, false).is_none());
        assert_eq!(opened(&satori, false, false, false).unwrap().0, 10);
        // The tag left behind by a doll since taken off changes nothing.
        assert!(opened(&worn(&[BACKPACK]), true, false, false).is_some());
        assert!(opened(&worn(&["minecraft:elytra"]), false, false, false).is_none());
    }

    #[test]
    fn it_stands_beside_a_worn_doll_and_alone_in_the_middle() {
        assert_eq!(place_on_back(&worn(&[BACKPACK])), Some((0, 1)));
        assert_eq!(place_on_back(&worn(&["minecraft:elytra", BACKPACK])), Some((0, 1)));
        assert_eq!(place_on_back(&worn(&["alice_dolls:aya_doll", BACKPACK])), None, "hidden by a doll");
        assert_eq!(place_on_back(&worn(&["alice_dolls:aya_doll"])), None);
    }

    #[test]
    fn who_wears_one_round_trips() {
        let list = vec![("Alex".to_owned(), 0, 1), ("Steve".to_owned(), 1, 2)];
        assert_eq!(decode(&encode(&list)), Some(list));
        assert_eq!(decode(&[]), Some(Vec::new()));
        assert_eq!(decode(b"x\n"), None);
    }

    #[test]
    fn the_slot_mask_reads_as_curios_writes_it() {
        for mask in [0, 0b1000, 511, 512, ALL_SLOTS] {
            assert_eq!(decode_mask(&encode_mask(&mask).unwrap()).unwrap(), mask);
        }
    }
}
