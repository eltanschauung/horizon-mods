use std::{
    fs,
    io::{self, Write},
    path::Path,
};

pub fn load(dir: &Path) -> io::Result<bool> {
    fs::create_dir_all(dir)?;
    let path = dir.join("gensokyo_portal.cfg");
    match fs::File::create_new(&path) {
        Ok(mut f) => {
            writeln!(f, "disable_vanilla_hostile_mobs = true")?;
            return Ok(true);
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    for line in fs::read_to_string(path)?.lines() {
        if let Some((key, value)) = line.split('#').next().unwrap_or_default().split_once('=')
            && key.trim() == "disable_vanilla_hostile_mobs"
        {
            return value
                .trim()
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "expected true or false"));
        }
    }
    Ok(true)
}

// Minecraft 26.3 entity-types.json, category "monster". Match full IDs so
// a mod using the same path or a vanilla base mob remains unaffected.
pub fn vanilla_monster(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:blaze"
            | "minecraft:bogged"
            | "minecraft:breeze"
            | "minecraft:camel_husk"
            | "minecraft:cave_spider"
            | "minecraft:creaking"
            | "minecraft:creeper"
            | "minecraft:drowned"
            | "minecraft:elder_guardian"
            | "minecraft:enderman"
            | "minecraft:endermite"
            | "minecraft:ender_dragon"
            | "minecraft:evoker"
            | "minecraft:ghast"
            | "minecraft:giant"
            | "minecraft:guardian"
            | "minecraft:hoglin"
            | "minecraft:husk"
            | "minecraft:illusioner"
            | "minecraft:magma_cube"
            | "minecraft:parched"
            | "minecraft:phantom"
            | "minecraft:piglin"
            | "minecraft:piglin_brute"
            | "minecraft:pillager"
            | "minecraft:ravager"
            | "minecraft:shulker"
            | "minecraft:silverfish"
            | "minecraft:skeleton"
            | "minecraft:slime"
            | "minecraft:spider"
            | "minecraft:stray"
            | "minecraft:sulfur_cube"
            | "minecraft:vex"
            | "minecraft:vindicator"
            | "minecraft:warden"
            | "minecraft:witch"
            | "minecraft:wither"
            | "minecraft:wither_skeleton"
            | "minecraft:zoglin"
            | "minecraft:zombie"
            | "minecraft:zombie_horse"
            | "minecraft:zombie_nautilus"
            | "minecraft:zombie_villager"
            | "minecraft:zombified_piglin"
    )
}
