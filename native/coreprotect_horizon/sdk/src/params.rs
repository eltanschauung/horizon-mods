//! A lookup's, rollback's or restore's parameters, written as CoreProtect's:
//! `u:<users> t:<time> r:<radius> a:<action> b:<blocks> e:<excluded>`.

/// Where a search looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Radius {
    /// Within this many blocks of the one searching (a cube, as CoreProtect's).
    Blocks(i32),
    /// The whole dimension the one searching is in.
    World,
    /// Every dimension.
    Global,
    /// The area selected with `/co sel` or `/co pos1`/`pos2`.
    Selection,
}

/// Which changes a search takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionFilter {
    Any,
    /// Blocks broken and placed.
    Block,
    /// Blocks broken.
    Broken,
    /// Blocks placed.
    Placed,
    /// Container transactions.
    Container,
    /// Items taken out of containers.
    Removed,
    /// Items put into containers.
    Added,
    /// Explosions.
    Explosion,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub users: Vec<String>,
    pub excluded_users: Vec<String>,
    /// How far back, in seconds.
    pub time: Option<u64>,
    pub radius: Option<Radius>,
    pub action: ActionFilter,
    /// Block or item ids (`minecraft:` may be left out).
    pub blocks: Vec<String>,
    pub excluded_blocks: Vec<String>,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            users: Vec::new(),
            excluded_users: Vec::new(),
            time: None,
            radius: None,
            action: ActionFilter::Any,
            blocks: Vec::new(),
            excluded_blocks: Vec::new(),
        }
    }
}

/// `2w3d4h5m6s`, or a plain number of seconds, as seconds; also `1.5h`.
pub fn parse_time(text: &str) -> Option<u64> {
    let text = text.trim().to_ascii_lowercase();
    if text.is_empty() {
        return None;
    }
    if let Ok(secs) = text.parse::<f64>() {
        return (secs >= 0.0).then_some(secs as u64);
    }
    let mut total = 0.0;
    let mut number = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
            continue;
        }
        let unit = match c {
            'w' => 604_800.0,
            'd' => 86_400.0,
            'h' => 3_600.0,
            'm' => 60.0,
            's' => 1.0,
            _ => return None,
        };
        let n: f64 = number.parse().ok()?;
        total += n * unit;
        number.clear();
    }
    if !number.is_empty() {
        return None;
    }
    Some(total as u64)
}

/// A block or item id with its namespace.
pub fn full_id(id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    if id.contains(':') { id } else { format!("minecraft:{id}") }
}

fn list(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// The parameters in `words`, or what is wrong with them.
pub fn parse(words: &[&str]) -> Result<Params, String> {
    let mut p = Params::default();
    for word in words {
        let Some((key, value)) = word.split_once(':') else {
            return Err(format!("\"{word}\" is no parameter: use u:, t:, r:, a:, b: or e:"));
        };
        match key.to_ascii_lowercase().as_str() {
            "u" | "user" | "users" => p.users.extend(list(value)),
            "t" | "time" => p.time = Some(parse_time(value).ok_or_else(|| format!("\"{value}\" is no time: try t:2h or t:3d12h"))?),
            "r" | "radius" => {
                p.radius = Some(match value.to_ascii_lowercase().as_str() {
                    "#world" => Radius::World,
                    "#global" => Radius::Global,
                    "#sel" | "#selection" | "#we" | "#worldedit" => Radius::Selection,
                    n => Radius::Blocks(
                        n.parse::<i32>().ok().filter(|&n| n >= 0).ok_or_else(|| format!("\"{value}\" is no radius: a number of blocks, #world, #global or #sel"))?,
                    ),
                })
            }
            "a" | "action" => {
                p.action = match value.to_ascii_lowercase().as_str() {
                    "block" => ActionFilter::Block,
                    "-block" | "break" | "broke" => ActionFilter::Broken,
                    "+block" | "place" | "placed" => ActionFilter::Placed,
                    "container" => ActionFilter::Container,
                    "-container" | "remove" | "removed" => ActionFilter::Removed,
                    "+container" | "add" | "added" => ActionFilter::Added,
                    "explosion" | "explode" => ActionFilter::Explosion,
                    _ => return Err(format!("\"{value}\" is no action: block, +block, -block, container, +container, -container or explosion")),
                }
            }
            "b" | "i" | "block" | "blocks" | "item" | "items" => p.blocks.extend(list(value).iter().map(|b| full_id(b))),
            "e" | "exclude" => {
                for v in list(value) {
                    // A name with a namespace, or one of the game's blocks, is a block; else a user.
                    if v.contains(':') || v.starts_with('#') && v.len() > 1 && v != "#explosion" {
                        p.excluded_blocks.push(full_id(&v));
                    } else {
                        p.excluded_users.push(v.clone());
                        p.excluded_blocks.push(full_id(&v));
                    }
                }
            }
            _ => return Err(format!("\"{key}:\" is no parameter: use u:, t:, r:, a:, b: or e:")),
        }
    }
    Ok(p)
}

/// The block id a state string names: `minecraft:oak_stairs[facing=east]` is `minecraft:oak_stairs`.
pub fn block_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// How long ago `secs` seconds was, as CoreProtect writes it: `0.25/h`, `3.10/d`.
pub fn ago(secs: u64) -> String {
    let s = secs as f64;
    if s < 60.0 {
        format!("{:.2}/s", s)
    } else if s < 3_600.0 {
        format!("{:.2}/m", s / 60.0)
    } else if s < 86_400.0 {
        format!("{:.2}/h", s / 3_600.0)
    } else {
        format!("{:.2}/d", s / 86_400.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_add_up() {
        assert_eq!(parse_time("2h"), Some(7_200));
        assert_eq!(parse_time("1w2d3h4m5s"), Some(604_800 + 172_800 + 10_800 + 240 + 5));
        assert_eq!(parse_time("1.5h"), Some(5_400));
        assert_eq!(parse_time("90"), Some(90));
        assert_eq!(parse_time("3x"), None);
        assert_eq!(parse_time("h"), None);
        assert_eq!(parse_time("5h3"), None);
    }

    #[test]
    fn parameters_read_as_coreprotects() {
        let p = parse(&["u:Steve,Alex", "t:3d", "r:20", "a:-block", "b:stone,mymod:thing", "e:Notch"]).unwrap();
        assert_eq!(p.users, vec!["Steve", "Alex"]);
        assert_eq!(p.time, Some(259_200));
        assert_eq!(p.radius, Some(Radius::Blocks(20)));
        assert_eq!(p.action, ActionFilter::Broken);
        assert_eq!(p.blocks, vec!["minecraft:stone", "mymod:thing"]);
        assert_eq!(p.excluded_users, vec!["Notch"]);
        assert_eq!(parse(&["r:#we"]).unwrap().radius, Some(Radius::Selection));
        assert_eq!(parse(&["r:#global"]).unwrap().radius, Some(Radius::Global));
        assert!(parse(&["r:-3"]).is_err());
        assert!(parse(&["x:1"]).is_err());
        assert!(parse(&["steve"]).is_err());
    }

    #[test]
    fn states_name_their_blocks() {
        assert_eq!(block_of("minecraft:oak_stairs[facing=east,half=top]"), "minecraft:oak_stairs");
        assert_eq!(block_of("minecraft:stone"), "minecraft:stone");
        assert_eq!(ago(30), "30.00/s");
        assert_eq!(ago(900), "15.00/m");
        assert_eq!(ago(5_400), "1.50/h");
    }
}
