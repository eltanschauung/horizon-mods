//! Babies drawn as they were before the baby redesign: each one the grown mob's model and textures
//! (and its overlays: wool, collars, a villager's clothes, a horse's markings), at the old sizes.
//!
//! Most were `AgeableListModel`s: the head drawn on its own, kept big (or a little smaller), moved
//! down and forward, and the body at half size, moved down to the ground. Villagers and squid were the
//! grown model at half size. The numbers are each model's from before the redesign.
//!
//! The server side reads what picks a baby's textures (its variant, colours, villager type) from its
//! saved data, a few times a second, for the drawing to use: a mob's drawing can't read it.

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, Flow, RenderLivingPreEvent, ModelPart, Tag};

/// How a baby is shrunk.
#[derive(Clone, Copy)]
enum Shape {
    /// `AgeableListModel`: the head at `head_scale`, moved by `head` (y, z in pixels); the rest at
    /// `body_scale`, moved down by `body_y` pixels.
    Split { head_scale: f32, head: [f32; 2], body_scale: f32, body_y: f32 },
    /// The whole grown model at this size.
    Whole(f32),
}

/// How its parts move.
#[derive(Clone, Copy, PartialEq)]
enum Anim {
    Quadruped,
    Chicken,
    /// Zombies' arms held out.
    Zombie,
    /// Arms swinging as it walks.
    Humanoid,
    Villager,
    Horse,
    Still,
}

struct Old {
    kind: &'static str,
    layer: &'static str,
    /// The texture when the server hasn't said which yet.
    texture: &'static str,
    shape: Shape,
    anim: Anim,
    /// The model's root parts drawn as the head.
    head: &'static [&'static str],
}

const QUAD_HEAD: &[&str] = &["head"];
const HUMAN_HEAD: &[&str] = &["head", "hat"];
const fn quad(y: f32, z: f32) -> Shape {
    Shape::Split { head_scale: 1.0, head: [y, z], body_scale: 0.5, body_y: 24.0 }
}
/// `HumanoidModel`'s: `AgeableListModel(true, 16, 0, 2, 2, 24)`.
const HUMANOID: Shape = Shape::Split { head_scale: 0.75, head: [16.0, 0.0], body_scale: 0.5, body_y: 24.0 };
/// `HoglinModel`'s: `(true, 8, 6, 1.9, 2, 24)`.
const HOGLIN: Shape = Shape::Split { head_scale: 1.5 / 1.9, head: [8.0, 6.0], body_scale: 0.5, body_y: 24.0 };
/// `HorseModel`'s: `(true, 16.2, 1.36, 2.7272, 2, 20)`.
const HORSE: Shape = Shape::Split { head_scale: 1.5 / 2.7272, head: [16.2, 1.36], body_scale: 0.5, body_y: 20.0 };

const OLD: &[Old] = &[
    Old { kind: "minecraft:cow", layer: "minecraft:cow#main", texture: "entity/cow/cow_temperate", shape: quad(10.0, 4.0), anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:mooshroom", layer: "minecraft:mooshroom#main", texture: "entity/cow/mooshroom_red", shape: quad(10.0, 4.0), anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:pig", layer: "minecraft:pig#main", texture: "entity/pig/pig_temperate", shape: quad(4.0, 4.0), anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:sheep", layer: "minecraft:sheep#main", texture: "entity/sheep/sheep", shape: quad(8.0, 4.0), anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:chicken", layer: "minecraft:chicken#main", texture: "entity/chicken/chicken_temperate", shape: quad(5.0, 2.0), anim: Anim::Chicken, head: QUAD_HEAD },
    Old { kind: "minecraft:wolf", layer: "minecraft:wolf#main", texture: "entity/wolf/wolf", shape: quad(5.0, 2.0), anim: Anim::Quadruped, head: QUAD_HEAD },
    // `OcelotModel`: `(true, 10, 4)`.
    Old {
        kind: "minecraft:cat",
        layer: "minecraft:cat#main",
        texture: "entity/cat/cat_tabby",
        shape: Shape::Split { head_scale: 0.75, head: [10.0, 4.0], body_scale: 0.5, body_y: 24.0 },
        anim: Anim::Quadruped,
        head: QUAD_HEAD,
    },
    Old {
        kind: "minecraft:ocelot",
        layer: "minecraft:ocelot#main",
        texture: "entity/cat/ocelot",
        shape: Shape::Split { head_scale: 0.75, head: [10.0, 4.0], body_scale: 0.5, body_y: 24.0 },
        anim: Anim::Quadruped,
        head: QUAD_HEAD,
    },
    // `RabbitModel.renderToBuffer`: the head at 0.5667, the body at 0.4.
    Old {
        kind: "minecraft:rabbit",
        layer: "minecraft:rabbit#main",
        texture: "entity/rabbit/rabbit_brown",
        shape: Shape::Split { head_scale: 0.566_666_7, head: [22.0, 2.0], body_scale: 0.4, body_y: 36.0 },
        anim: Anim::Still,
        head: &["head", "left_ear", "right_ear", "nose"],
    },
    Old { kind: "minecraft:zombie", layer: "minecraft:zombie#main", texture: "entity/zombie/zombie", shape: HUMANOID, anim: Anim::Zombie, head: HUMAN_HEAD },
    Old { kind: "minecraft:husk", layer: "minecraft:husk#main", texture: "entity/zombie/husk", shape: HUMANOID, anim: Anim::Zombie, head: HUMAN_HEAD },
    Old { kind: "minecraft:drowned", layer: "minecraft:drowned#main", texture: "entity/zombie/drowned", shape: HUMANOID, anim: Anim::Zombie, head: HUMAN_HEAD },
    Old {
        kind: "minecraft:zombie_villager",
        layer: "minecraft:zombie_villager#main",
        texture: "entity/zombie_villager/zombie_villager",
        shape: HUMANOID,
        anim: Anim::Zombie,
        head: HUMAN_HEAD,
    },
    Old { kind: "minecraft:piglin", layer: "minecraft:piglin#main", texture: "entity/piglin/piglin", shape: HUMANOID, anim: Anim::Humanoid, head: HUMAN_HEAD },
    Old {
        kind: "minecraft:zombified_piglin",
        layer: "minecraft:zombified_piglin#main",
        texture: "entity/piglin/zombified_piglin",
        shape: HUMANOID,
        anim: Anim::Zombie,
        head: HUMAN_HEAD,
    },
    // `VillagerRenderer.scale`: 0.9375, and half that for a child.
    Old { kind: "minecraft:villager", layer: "minecraft:villager#main", texture: "entity/villager/villager", shape: Shape::Whole(0.468_75), anim: Anim::Villager, head: &[] },
    Old { kind: "minecraft:hoglin", layer: "minecraft:hoglin#main", texture: "entity/hoglin/hoglin", shape: HOGLIN, anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:zoglin", layer: "minecraft:zoglin#main", texture: "entity/hoglin/zoglin", shape: HOGLIN, anim: Anim::Quadruped, head: QUAD_HEAD },
    Old { kind: "minecraft:horse", layer: "minecraft:horse#main", texture: "entity/horse/horse_white", shape: HORSE, anim: Anim::Horse, head: &["head_parts"] },
    Old { kind: "minecraft:donkey", layer: "minecraft:donkey#main", texture: "entity/horse/donkey", shape: HORSE, anim: Anim::Horse, head: &["head_parts"] },
    Old { kind: "minecraft:mule", layer: "minecraft:mule#main", texture: "entity/horse/mule", shape: HORSE, anim: Anim::Horse, head: &["head_parts"] },
    Old {
        kind: "minecraft:skeleton_horse",
        layer: "minecraft:skeleton_horse#main",
        texture: "entity/horse/horse_skeleton",
        shape: HORSE,
        anim: Anim::Horse,
        head: &["head_parts"],
    },
    Old {
        kind: "minecraft:zombie_horse",
        layer: "minecraft:zombie_horse#main",
        texture: "entity/horse/horse_zombie",
        shape: HORSE,
        anim: Anim::Horse,
        head: &["head_parts"],
    },
    Old { kind: "minecraft:squid", layer: "minecraft:squid#main", texture: "entity/squid/squid", shape: Shape::Whole(0.5), anim: Anim::Still, head: &[] },
    Old { kind: "minecraft:glow_squid", layer: "minecraft:glow_squid#main", texture: "entity/squid/glow_squid", shape: Shape::Whole(0.5), anim: Anim::Still, head: &[] },
];

fn old(kind: &str) -> Option<&'static Old> {
    OLD.iter().find(|o| o.kind == kind)
}

/// What a baby looks like, as its saved data says: its textures on its model, and its overlays.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    texture: String,
    /// Another layer (or the same) drawn over it: layer, texture, tint.
    overlays: Vec<(String, String, u32)>,
}

static LOOKS: LazyLock<Mutex<HashMap<u32, Look>>> = LazyLock::new(Default::default);

/// The looks go from the server to its players' clients on this channel: a client can't read a
/// mob's saved data, and on a server (not single player) it has nothing else to draw them from.
pub const CHANNEL: &str = "misogynist_unexpansion_native:baby_looks";
/// A message stays under the 30 000 bytes a mod message may be.
const MESSAGE_MAX: usize = 28_000;
/// Scans (of a few a second) between sending the same looks again, for players who just came.
const RESEND_EVERY: u32 = 10;

/// What was last sent for each dimension, and how many scans ago.
static SENT: LazyLock<Mutex<HashMap<String, (Vec<Vec<u8>>, u32)>>> = LazyLock::new(Default::default);

/// The looks as messages, each `first` byte (1 for the first, which replaces what the client
/// has, 0 for the rest) then one line a baby: `id\ttexture\tlayer,texture,tint;...`.
fn encode(looks: &[(u32, Look)]) -> Vec<Vec<u8>> {
    let mut messages = vec![vec![1u8]];
    for (id, look) in looks {
        let overlays: Vec<String> = look.overlays.iter().map(|(l, t, c)| format!("{l},{t},{c}")).collect();
        let line = format!("{id}\t{}\t{}\n", look.texture, overlays.join(";"));
        if messages.last().is_some_and(|m| m.len() + line.len() > MESSAGE_MAX) {
            messages.push(vec![0u8]);
        }
        if let Some(m) = messages.last_mut() {
            m.extend_from_slice(line.as_bytes());
        }
    }
    messages
}

/// A message back into looks, and whether it replaces what the client has.
fn decode(data: &[u8]) -> Option<(bool, Vec<(u32, Look)>)> {
    let (&first, rest) = data.split_first()?;
    let text = std::str::from_utf8(rest).ok()?;
    let looks = text
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let id = f.next()?.parse().ok()?;
            let texture = f.next()?.to_owned();
            let overlays = f
                .next()
                .unwrap_or("")
                .split(';')
                .filter(|o| !o.is_empty())
                .filter_map(|o| {
                    let mut p = o.split(',');
                    Some((p.next()?.to_owned(), p.next()?.to_owned(), p.next()?.parse().ok()?))
                })
                .collect();
            Some((id, Look { texture, overlays }))
        })
        .collect();
    Some((first == 1, looks))
}

/// On a client: the looks its server sent.
pub fn received(data: &[u8]) {
    let Some((replace, looks)) = decode(data) else { return };
    if let Ok(mut l) = LOOKS.lock() {
        if replace {
            l.clear();
        }
        l.extend(looks);
    }
}

pub fn clear() {
    if let Ok(mut looks) = LOOKS.lock() {
        looks.clear();
    }
    if let Ok(mut baked) = BAKED.lock() {
        baked.clear();
    }
}

/// The looks of `dimension` sent to the players in it, when they changed or now and then.
fn send(host: &mut dyn mod_api::ServerHost, level: mod_api::LevelRef, found: &[(u32, Look)]) {
    let dimension = level.dimension_id().to_owned();
    let mut sorted = found.to_vec();
    sorted.sort_by_key(|(id, _)| *id);
    let messages = encode(&sorted);
    let due = SENT.lock().is_ok_and(|mut s| {
        let entry = s.entry(dimension.to_owned()).or_default();
        entry.1 += 1;
        let due = entry.0 != messages || entry.1 >= RESEND_EVERY;
        if due {
            *entry = (messages.clone(), 0);
        }
        due
    });
    if !due {
        return;
    }
    for player in level.online_players(host).unwrap_or_default() {
        for message in &messages {
            // A play custom-payload body starts with the VarInt identifier length.
            let mut body = Vec::with_capacity(1 + CHANNEL.len() + message.len());
            body.push(CHANNEL.len() as u8);
            body.extend(CHANNEL.as_bytes());
            body.extend(message);
            let id = mod_api::Identifier::parse("minecraft:custom_payload").unwrap();
            let _ = host.player_send_packet(player, mod_api::ClientboundPlayPacket::new(id, body));
        }
    }
}

/// `DyeColor.getTextureDiffuseColor`, by dye id.
const DYES: [u32; 16] = [
    0xF9FFFE, 0xF9801D, 0xC74EBD, 0x3AB3DA, 0xFED83D, 0x80C71F, 0xF38BAA, 0x474F52, 0x9D9D97, 0x169C9C, 0x8932B8,
    0x3C44AA, 0x835432, 0x5E7C16, 0xB02E26, 0x1D1D21,
];
const HORSE_COLOURS: [&str; 7] = ["white", "creamy", "chestnut", "brown", "black", "gray", "darkbrown"];
const MARKINGS: [&str; 5] = ["", "white", "whitefield", "whitedots", "blackdots"];

fn number(tag: &Compound, key: &str) -> Option<i64> {
    match tag.get(&key.into())? {
        Tag::Byte(n) => Some(i64::from(*n)),
        Tag::Short(n) => Some(i64::from(*n)),
        Tag::Int(n) => Some(i64::from(*n)),
        Tag::Long(n) => Some(*n),
        _ => None,
    }
}

fn text(tag: &Compound, key: &str) -> Option<String> {
    match tag.get(&key.into())? {
        Tag::String(s) => {
            let s = String::from_utf16_lossy(&s.0);
            Some(s.strip_prefix("minecraft:").unwrap_or(&s).to_owned())
        }
        _ => None,
    }
}

fn dye(n: Option<i64>, default: usize) -> u32 {
    DYES[n.map_or(default, |n| (n as usize) & 15)]
}

/// A villager's (or zombie villager's) type: `VillagerData.type`.
fn villager_type(tag: &Compound) -> String {
    match tag.get(&"VillagerData".into()) {
        Some(Tag::Compound(d)) => text(d, "type").unwrap_or_else(|| "plains".into()),
        _ => "plains".into(),
    }
}

fn look_of(o: &Old, tag: &Compound) -> Look {
    let mut look = Look { texture: o.texture.to_owned(), overlays: Vec::new() };
    let tame = tag.get(&"Owner".into()).is_some();
    match o.kind {
        "minecraft:mooshroom" => {
            if text(tag, "Type").as_deref() == Some("brown") {
                look.texture = "entity/cow/mooshroom_brown".into();
            }
        }
        "minecraft:sheep" => {
            if number(tag, "Sheared").unwrap_or(0) == 0 {
                let colour = dye(number(tag, "Color"), 0);
                look.overlays.push(("minecraft:sheep#wool".into(), "entity/sheep/sheep_wool".into(), colour));
            }
        }
        "minecraft:wolf" => {
            // Every wolf is the original (pale) one, whatever variant it was given.
            let file = "wolf";
            let state = if tame {
                "_tame"
            } else if tag.get(&"angry_at".into()).is_some() {
                "_angry"
            } else {
                ""
            };
            look.texture = format!("entity/wolf/{file}{state}");
            if tame {
                look.overlays.push(("minecraft:wolf#main".into(), "entity/wolf/wolf_collar".into(), dye(number(tag, "CollarColor"), 14)));
            }
        }
        "minecraft:cat" => {
            let variant = text(tag, "variant").unwrap_or_else(|| "tabby".into());
            look.texture = format!("entity/cat/cat_{variant}");
            if tame {
                look.overlays.push(("minecraft:cat#collar".into(), "entity/cat/cat_collar".into(), dye(number(tag, "CollarColor"), 14)));
            }
        }
        "minecraft:rabbit" => {
            let name = match number(tag, "RabbitType").unwrap_or(0) {
                1 => "white",
                2 => "black",
                3 => "white_splotched",
                4 => "gold",
                5 => "salt",
                99 => "caerbannog",
                _ => "brown",
            };
            look.texture = format!("entity/rabbit/rabbit_{name}");
        }
        "minecraft:drowned" => {
            look.overlays.push(("minecraft:drowned#outer".into(), "entity/zombie/drowned_outer_layer".into(), 0xFF_FF_FF));
        }
        "minecraft:villager" => {
            let t = villager_type(tag);
            look.overlays.push((o.layer.into(), format!("entity/villager/type/{t}"), 0xFF_FF_FF));
        }
        "minecraft:zombie_villager" => {
            let t = villager_type(tag);
            look.overlays.push((o.layer.into(), format!("entity/zombie_villager/type/{t}"), 0xFF_FF_FF));
        }
        "minecraft:horse" => {
            let v = number(tag, "Variant").unwrap_or(0);
            let colour = HORSE_COLOURS[((v & 0xFF) as usize).min(6)];
            look.texture = format!("entity/horse/horse_{colour}");
            let mark = MARKINGS[(((v >> 8) & 0xFF) as usize).min(4)];
            if !mark.is_empty() {
                look.overlays.push((o.layer.into(), format!("entity/horse/horse_markings_{mark}"), 0xFF_FF_FF));
            }
        }
        _ => {}
    }
    look
}

/// Scans between reads of a baby's saved data (its look kept from the last read in between): a
/// sheep's wool or a wolf's collar shows within about four seconds.
const REREAD: u32 = 8;

/// On the server, by dimension: each baby's look as last read, and the scan it counts from.
static READ: LazyLock<Mutex<HashMap<String, HashMap<u32, (Look, u32)>>>> = LazyLock::new(Default::default);

/// Scans so far, for `REREAD`.
static PASS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether a look read in scan `at` is to be read again in scan `pass`.
fn due(pass: u32, at: u32) -> bool {
    pass.wrapping_sub(at) >= REREAD
}

/// The scan a look read now counts from: spread by id, so babies seen together aren't read again
/// all in the same scan.
fn counted_from(pass: u32, id: u32) -> u32 {
    pass.wrapping_sub(id % REREAD)
}

/// On the server, a few times a second, while players are in the dimension: what each baby of
/// these kinds looks like. Whether a mob is a baby is its living flag (no saved data read for the
/// grown ones); a baby's saved data is read when it is first seen and every `REREAD` scans after.
pub fn scan(host: &mut dyn mod_api::ServerHost, level: mod_api::LevelRef) {
    if level.online_players(host).is_none_or(|p| p.is_empty()) {
        return;
    }
    let pass = PASS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let Ok(mut read) = READ.lock() else { return };
    let cache = read.entry(level.dimension_id().to_owned()).or_default();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for entity in level.all_entities(host).unwrap_or_default() {
        let id = entity.id();
        let Some(kind) = entity.kind(host).map(|key| key.id(host)) else { continue };
        let Some(o) = old(&kind) else { continue };
        if !host.living(entity).and_then(|l| l.baby(host)).unwrap_or(false) {
            continue;
        }
        let look = match cache.get(&id) {
            Some((look, at)) if !due(pass, *at) => look.clone(),
            _ => {
                let Some(tag) = entity.nbt(host) else { continue };
                let look = look_of(o, &tag);
                cache.insert(id, (look.clone(), counted_from(pass, id)));
                look
            }
        };
        seen.insert(id);
        found.push((id, look));
    }
    cache.retain(|id, _| seen.contains(id));
    drop(read);
    // To the players' clients: on a server they draw from these, not from the server's own.
    send(host, level, &found);
    if let Ok(mut looks) = LOOKS.lock() {
        looks.retain(|id, _| seen.contains(id));
        looks.extend(found);
    }
}

/// The grown models, baked once.
static BAKED: LazyLock<Mutex<HashMap<String, ModelPart>>> = LazyLock::new(Default::default);

fn set(root: &mut ModelPart, name: &str, f: impl FnOnce(&mut ModelPart)) {
    if let Some(p) = root.get_child_mut(name) {
        f(p);
    }
}

/// The setupAnim of each kind of model, by its parts' names.
fn pose(root: &mut ModelPart, anim: Anim, mob: &mod_api::MobRender<'_>) {
    root.reset_all_poses();
    let (yaw, pitch) = (mob.head_yaw.to_radians(), mob.pitch.to_radians());
    let pos = mob.walk_position * 0.6662;
    let speed = mob.walk_speed;
    let head = |root: &mut ModelPart| {
        set(root, "head", |p| {
            p.x_rot = pitch;
            p.y_rot = yaw;
        })
    };
    match anim {
        Anim::Quadruped => {
            head(root);
            let swing = pos.cos() * 1.4 * speed;
            for (name, sign) in [("right_hind_leg", 1.0), ("left_front_leg", 1.0), ("left_hind_leg", -1.0), ("right_front_leg", -1.0)] {
                set(root, name, |p| p.x_rot = swing * sign);
            }
        }
        Anim::Chicken => {
            head(root);
            let swing = pos.cos() * 1.4 * speed;
            set(root, "right_leg", |p| p.x_rot = swing);
            set(root, "left_leg", |p| p.x_rot = -swing);
            let flap = if mob.on_ground { 0.0 } else { ((mob.age * 1.3).sin() + 1.0) * 0.6 };
            set(root, "right_wing", |p| p.z_rot = flap);
            set(root, "left_wing", |p| p.z_rot = -flap);
        }
        Anim::Zombie | Anim::Humanoid | Anim::Villager => {
            head(root);
            let legs = if anim == Anim::Villager { 0.5 } else { 1.0 };
            set(root, "right_leg", |p| p.x_rot = pos.cos() * 1.4 * speed * legs);
            set(root, "left_leg", |p| p.x_rot = (pos + PI).cos() * 1.4 * speed * legs);
            match anim {
                // AnimationUtils.animateZombieArms: held out, bobbing.
                Anim::Zombie => {
                    let bob = (mob.age * 0.067).sin() * 0.05;
                    set(root, "right_arm", |p| p.x_rot = -PI / 2.25 + bob);
                    set(root, "left_arm", |p| p.x_rot = -PI / 2.25 - bob);
                }
                Anim::Humanoid => {
                    set(root, "right_arm", |p| p.x_rot = (pos + PI).cos() * speed);
                    set(root, "left_arm", |p| p.x_rot = pos.cos() * speed);
                }
                _ => {}
            }
        }
        Anim::Horse => {
            set(root, "head_parts", |p| p.x_rot = PI / 6.0 + pitch);
            let swing = pos.cos() * 1.4 * speed;
            for (name, sign) in [("right_hind_leg", 1.0), ("left_front_leg", 1.0), ("left_hind_leg", -1.0), ("right_front_leg", -1.0)] {
                set(root, name, |p| p.x_rot = swing * sign);
            }
        }
        Anim::Still => {}
    }
}

/// Shows only the head parts (`head`), or only the rest, anywhere in the tree: a head inside the
/// body (the rabbit's) draws alone in the head pass, its parents' own faces left out.
fn show(part: &mut ModelPart, parts: &[&str], head: bool, in_head: bool) {
    for (name, child) in part.children_mut() {
        let h = in_head || parts.iter().any(|p| name == *p);
        if head {
            child.visible = true;
            child.skip_draw = !h;
        } else {
            child.visible = !h;
        }
        show(child, parts, head, h);
    }
}

/// Each part's `skip_draw`, in the tree's order, to put back after a pass changed them.
fn skips(part: &mut ModelPart, out: &mut Vec<bool>) {
    for (_, child) in part.children_mut() {
        out.push(child.skip_draw);
        skips(child, out);
    }
}

fn restore(part: &mut ModelPart, flags: &mut impl Iterator<Item = bool>) {
    for (_, child) in part.children_mut() {
        child.visible = true;
        child.skip_draw = flags.next().unwrap_or(false);
        restore(child, flags);
    }
}

/// Draws a baby of one of these kinds the old way. Continue for anything else.
pub fn draw(host: &dyn mod_api::ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
    let mob = event.entity;
    if !mob.baby {
        return Flow::Continue;
    }
    let Some(o) = old(mob.kind) else { return Flow::Continue };
    let look = LOOKS.lock().ok().and_then(|l| l.get(&mob.id).cloned()).unwrap_or_else(|| Look {
        texture: o.texture.to_owned(),
        overlays: Vec::new(),
    });
    // The model and its overlays' models, each with its texture and tint.
    let mut passes: Vec<(String, String, u32)> = vec![(o.layer.to_owned(), look.texture.clone(), 0xFF_FF_FF)];
    passes.extend(look.overlays.iter().cloned());
    // Its armour after them: the grown armour models, shrunk as the body is. Not flashed red.
    let living = host.entity(mob.id).and_then(|e| host.living(e));
    let skin = passes.len();
    if let Some(l) = living
        && matches!(o.anim, Anim::Zombie | Anim::Humanoid)
    {
        passes.extend(armour(host, o, l));
    }
    let Ok(mut baked) = BAKED.lock() else { return Flow::Continue };
    for (layer, _, _) in &passes {
        if !baked.contains_key(layer) {
            let Some(part) = host.bake_layer(layer) else {
                if layer == o.layer {
                    return Flow::Continue;
                }
                continue;
            };
            baked.insert(layer.clone(), part);
        }
    }
    let hurt = mob.hurt_time > 0 || mob.death_time > 0;
    let burning = host.entity(mob.id).and_then(|e| e.fire_ticks(host)).unwrap_or(0) > 0;
    let draw = &mut *event.draw;
    if burning {
        flames(draw, mob.kind);
    }
    draw.push();
    if mob.death_time > 0 {
        // LivingEntityRenderer.setupRotations: it tips over onto its side as it dies (this
        // draw is turned half round from vanilla's, so the other way about z).
        let f = ((mob.death_time as f32 + mob.partial - 1.0) / 20.0 * 1.6).max(0.0).sqrt().min(1.0);
        draw.rotate_about([0.0, 0.0, 1.0], -f * 90.0, [0.0; 3]);
    }
    if let Shape::Whole(s) = o.shape {
        draw.scale([s, s, s]);
    }
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501, 0.0]);
    for (i, (layer, texture, tint)) in passes.iter().enumerate() {
        let Some(root) = baked.get_mut(layer) else { continue };
        pose(root, o.anim, mob);
        let tint = if hurt && i < skin { tint & 0xFF_99_99 } else { *tint };
        match o.shape {
            Shape::Whole(_) => {
                draw.model_part(root, texture, 0xFF00_0000 | tint);
            }
            Shape::Split { head_scale, head, body_scale, body_y } => {
                // AgeableListModel.renderToBuffer for the young.
                let mut flags = Vec::new();
                skips(root, &mut flags);
                show(root, o.head, true, false);
                draw.push();
                draw.scale([head_scale, head_scale, head_scale]);
                draw.translate([0.0, head[0] / 16.0, head[1] / 16.0]);
                draw.model_part(root, texture, 0xFF00_0000 | tint);
                draw.pop();
                restore(root, &mut flags.iter().copied());
                show(root, o.head, false, false);
                draw.push();
                draw.scale([body_scale, body_scale, body_scale]);
                draw.translate([0.0, body_y / 16.0, 0.0]);
                draw.model_part(root, texture, 0xFF00_0000 | tint);
                draw.pop();
                restore(root, &mut flags.iter().copied());
            }
        }
    }
    // What it holds, in the hands of the posed model (the body's size for a split one).
    if let Some(l) = living
        && let Some(root) = baked.get(o.layer)
    {
        draw.push();
        if let Shape::Split { body_scale, body_y, .. } = o.shape {
            draw.scale([body_scale, body_scale, body_scale]);
            draw.translate([0.0, body_y / 16.0, 0.0]);
        }
        held(host, draw, root, l, mob.id);
        draw.pop();
    }
    draw.pop();
    Flow::Cancel
}

/// `HumanoidArmorLayer`'s models and textures for what `living` wears: the grown ones (`humanoid`,
/// `humanoid_leggings`), leather tinted with its overlay over it.
fn armour(host: &dyn mod_api::ClientHost, o: &Old, living: mod_api::LivingRef) -> Vec<(String, String, u32)> {
    use mod_api::EquipmentSlot as S;
    let mut out = Vec::new();
    let Some(base) = o.layer.strip_suffix("#main") else { return out };
    for (slot, part) in [(S::Head, "helmet"), (S::Chest, "chestplate"), (S::Legs, "leggings"), (S::Feet, "boots")] {
        let Some(stack) = living.equipment(host, slot) else { continue };
        let id = stack.item().id(host);
        let Some(material) = id
            .strip_prefix("minecraft:")
            .and_then(|n| n.strip_suffix(part))
            .and_then(|n| n.strip_suffix('_'))
        else {
            continue;
        };
        let asset = match material {
            "golden" => "gold",
            "turtle" => "turtle_scute",
            other => other,
        };
        let folder = if part == "leggings" { "humanoid_leggings" } else { "humanoid" };
        let model = format!("{base}#{part}");
        if asset == "leather" {
            out.push((model.clone(), format!("entity/equipment/{folder}/leather"), dyed(&stack).unwrap_or(0xA0_65_40)));
            out.push((model, format!("entity/equipment/{folder}/leather_overlay"), 0xFF_FF_FF));
        } else {
            out.push((model, format!("entity/equipment/{folder}/{asset}"), 0xFF_FF_FF));
        }
    }
    out
}

/// A stack's `minecraft:dyed_color`, as a number or as `{rgb: n}`.
fn dyed(stack: &mod_api::ItemStack) -> Option<u32> {
    match stack.components()?.as_nbt().get(&"minecraft:dyed_color".into())? {
        Tag::Int(n) => Some(*n as u32 & 0xFF_FF_FF),
        Tag::Compound(c) => number(c, "rgb").map(|n| n as u32 & 0xFF_FF_FF),
        _ => None,
    }
}

/// `ItemInHandLayer`: the main hand's stack in the right arm, the off hand's in the left, under a
/// pose in the model's frame.
fn held(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, root: &ModelPart, living: mod_api::LivingRef, id: u32) {
    use mod_api::{EquipmentSlot as S, ItemDisplayContext as D};
    for (slot, arm, display, side) in [(S::MainHand, "right_arm", D::ThirdPersonRightHand, 1.0), (S::OffHand, "left_arm", D::ThirdPersonLeftHand, -1.0)] {
        let Some(stack) = living.equipment(host, slot) else { continue };
        let Some(p) = root.get_child(arm) else { continue };
        draw.push();
        // ModelPart.translateAndRotate: moved, then turned about z, y and x.
        draw.translate([p.x / 16.0, p.y / 16.0, p.z / 16.0]);
        draw.rotate_about([0.0, 0.0, 1.0], p.z_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], p.y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], p.x_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.translate([side / 16.0, 0.125, -0.625]);
        draw.item(&stack, display, None, id as i32);
        draw.pop();
    }
}

/// The grown mob's box (`EntityType` width and height): a baby's is half.
fn grown_size(kind: &str) -> [f32; 2] {
    match kind {
        "minecraft:cow" | "minecraft:mooshroom" => [0.9, 1.4],
        "minecraft:pig" => [0.9, 0.9],
        "minecraft:sheep" => [0.9, 1.3],
        "minecraft:chicken" => [0.4, 0.7],
        "minecraft:wolf" => [0.6, 0.85],
        "minecraft:cat" | "minecraft:ocelot" => [0.6, 0.7],
        "minecraft:rabbit" => [0.49, 0.5],
        "minecraft:hoglin" | "minecraft:zoglin" => [1.3965, 1.4],
        "minecraft:horse" | "minecraft:skeleton_horse" | "minecraft:zombie_horse" => [1.3965, 1.6],
        "minecraft:donkey" => [1.3965, 1.5],
        "minecraft:mule" => [1.3965, 1.6],
        "minecraft:squid" | "minecraft:glow_squid" => [0.8, 0.8],
        _ => [0.6, 1.95],
    }
}

/// `EntityRenderer`'s flames on a burning baby, its height in shrinking layers of fire as vanilla
/// stacks them, on two crossed planes (this draw doesn't know where the camera is), lit full.
fn flames(draw: &mut dyn mod_api::BlockEntityDrawContext, kind: &str) {
    let [w, h] = grown_size(kind).map(|s| s * 0.5);
    let scale = w * 1.4;
    let light = draw.light();
    draw.set_light(0x00F0_00F0);
    let mut remaining = h / scale;
    let (mut half, mut y, mut i) = (0.5f32, 0.0f32, 0);
    while remaining > 0.0 {
        let sprite = if i % 2 == 0 { "block/fire_0" } else { "block/fire_1" };
        let uv = if (i / 2) % 2 == 0 { [0.0, 0.0, 16.0, 16.0] } else { [16.0, 0.0, 0.0, 16.0] };
        let (a, top, bottom) = (half * scale, (y + 1.4) * scale, y * scale);
        for plane in [
            [[-a, top, 0.0], [-a, bottom, 0.0], [a, bottom, 0.0], [a, top, 0.0]],
            [[0.0, top, -a], [0.0, bottom, -a], [0.0, bottom, a], [0.0, top, a]],
        ] {
            draw.quad(sprite, plane, uv, 0xFF_FF_FF);
            let back = [plane[3], plane[2], plane[1], plane[0]];
            draw.quad(sprite, back, uv, 0xFF_FF_FF);
        }
        remaining -= 0.45;
        y += 0.45;
        half *= 0.9;
        i += 1;
    }
    draw.set_light(light);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_go_to_the_clients_and_back() {
        let looks = vec![
            (7, Look { texture: "entity/horse/horse_white".into(), overlays: vec![("minecraft:horse".into(), "entity/horse/horse_markings_white".into(), 0xFFFFFF)] }),
            (9, Look { texture: "entity/sheep/sheep".into(), overlays: vec![] }),
        ];
        let messages = encode(&looks);
        assert_eq!(messages.len(), 1);
        assert_eq!(decode(&messages[0]), Some((true, looks)));
    }

    #[test]
    fn many_looks_split_under_the_message_cap() {
        let looks: Vec<(u32, Look)> = (0..2000).map(|i| (i, Look { texture: "entity/villager/villager".into(), overlays: vec![("minecraft:villager".into(), "entity/villager/type/plains".into(), 16777215)] })).collect();
        let messages = encode(&looks);
        assert!(messages.len() > 1 && messages.iter().all(|m| m.len() <= MESSAGE_MAX));
        assert_eq!(messages.iter().filter(|m| m[0] == 1).count(), 1);
        let back: usize = messages.iter().map(|m| decode(m).unwrap().1.len()).sum();
        assert_eq!(back, 2000);
    }
}

#[cfg(test)]
mod scan_tests {
    use super::*;

    #[test]
    fn a_babys_look_is_read_again_every_few_scans_spread_by_id() {
        for id in 0..40u32 {
            let at = counted_from(100, id);
            // Kept for a while after the read, read again within `REREAD` scans.
            assert!(!due(100, at));
            assert!((100..100 + REREAD).any(|p| due(p + 1, at)));
        }
        // Babies seen together come due in different scans.
        let first: HashSet<u32> = (0..REREAD).map(|id| (100..).find(|&p| due(p, counted_from(100, id))).unwrap()).collect();
        assert_eq!(first.len(), REREAD as usize);
        // Counting wraps.
        assert!(due(3, u32::MAX - 10));
    }
}
