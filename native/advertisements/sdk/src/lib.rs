use mod_api::{
    ConfigPath, Hooks, ServerHost, ServerStoppedEvent, ServerTickEvent, ServerTickPhase, Text,
};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

const CONFIG: &str = "suffix=Server\nsuffix_color=gold\ninterval_minutes=10\n";
const EXAMPLE: &str = "Find {gold}Broom Training Manuals{default} in loot chests in order to use Magic Brooms effectively.\n";

fn read(host: &dyn ServerHost, name: &str, default: &str) -> Option<String> {
    let files = host.config_files();
    let path = ConfigPath::new(name).ok()?;
    if files.stat(&path).ok()?.is_none() {
        files.write(&path, default.as_bytes()).ok()?;
        return Some(default.into());
    }
    String::from_utf8(files.read(&path).ok()?).ok()
}

fn color(s: &str) -> Option<&str> {
    let s = match s {
        "lightred" => "#FF8080",
        "lightgreen" => "#90EE90",
        "pink" => "#FFC0CB",
        "teal" => "#008080",
        other => other,
    };
    valid_color(s).then_some(s)
}

fn valid_color(s: &str) -> bool {
    matches!(
        s,
        "black"
            | "dark_blue"
            | "dark_green"
            | "dark_aqua"
            | "dark_red"
            | "dark_purple"
            | "gold"
            | "gray"
            | "dark_gray"
            | "blue"
            | "green"
            | "aqua"
            | "red"
            | "light_purple"
            | "yellow"
            | "white"
    ) || (s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|c| c.is_ascii_hexdigit()))
}

fn styled(text: &str, color: Option<&str>) -> Text {
    let mut part = Text::literal(text);
    part.style.color = color.map(str::to_owned);
    part
}

fn message(prefix: &str, tint: &str, line: &str) -> Text {
    let mut root = Text::literal("");
    root.children
        .push(styled(&format!("[{prefix}]"), Some(tint)));
    root.children.push(Text::literal(" "));
    let mut active = None;
    let mut start = 0;
    for (i, _) in line.match_indices('{') {
        let Some((tag, _)) = line[i + 1..].split_once('}') else {
            break;
        };
        let next = match tag {
            "default" => None,
            _ => match color(tag) {
                Some(c) => Some(c),
                None => continue,
            },
        };
        if start < i {
            root.children.push(styled(&line[start..i], active));
        }
        active = next;
        start = i + tag.len() + 2;
    }
    if start < line.len() {
        root.children.push(styled(&line[start..], active));
    }
    root
}

fn settings(raw: &str) -> (&str, &str, Duration) {
    let (mut prefix, mut tint, mut minutes) = ("Server", "gold", 10u32);
    for (key, value) in raw.lines().filter_map(|s| s.split_once('=')) {
        let value = value.trim();
        match key.trim() {
            "suffix" => prefix = value,
            "suffix_color" => tint = color(value).unwrap_or(tint),
            "interval_minutes" => minutes = value.parse().unwrap_or(10),
            _ => {}
        }
    }
    (
        prefix,
        tint,
        Duration::from_secs(u64::from(minutes.max(1)) * 60),
    )
}

#[derive(Default)]
struct Schedule {
    check: Option<Instant>,
    last: Option<Instant>,
    index: usize,
}

#[derive(Default)]
struct Mod(Mutex<Schedule>);

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. })
            || !host.on("advertisements")
        {
            return;
        }
        let now = Instant::now();
        let mut state = self.0.lock().unwrap();
        if state.check.is_some_and(|next| now < next) {
            return;
        }
        state.check = Some(now + Duration::from_secs(5));
        let Some(config) = read(host, "advertisements.cfg", CONFIG) else {
            return;
        };
        let (prefix, tint, interval) = settings(&config);
        if state.last.is_none() {
            state.last = Some(now);
            let _ = read(host, "advertisements.txt", EXAMPLE);
            return;
        }
        if now.duration_since(state.last.unwrap()) < interval {
            return;
        }
        let players = host.players().server_players();
        if players.is_empty() {
            return;
        }
        let Some(data) = read(host, "advertisements.txt", EXAMPLE) else {
            return;
        };
        let lines: Vec<_> = data
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if lines.is_empty() {
            return;
        }
        let index = state.index % lines.len();
        let msg = message(prefix, tint, lines[index]);
        state.index = index + 1;
        state.last = Some(now);
        drop(state);
        for player in players {
            let _ = player.tell(host, msg.clone());
        }
    }
    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        *self.0.lock().unwrap() = Schedule::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formatted_example() {
        let (name, c, d) = settings(CONFIG);
        assert_eq!(d.as_secs(), 600);
        assert_eq!(
            message(name, c, EXAMPLE.trim()).children,
            vec![
                styled("[Server]", Some("gold")),
                Text::literal(" "),
                Text::literal("Find "),
                styled("Broom Training Manuals", Some("gold")),
                Text::literal(" in loot chests in order to use Magic Brooms effectively.")
            ]
        );
    }
    #[test]
    fn aliases_preserve_tag_boundaries() {
        for (tag, hex) in [
            ("lightred", "#FF8080"),
            ("lightgreen", "#90EE90"),
            ("pink", "#FFC0CB"),
            ("teal", "#008080"),
        ] {
            let msg = message("News", "red", &format!("{{{tag}}}A{{default}}B"));
            assert_eq!(msg.children[2], styled("A", Some(hex)));
            assert_eq!(msg.children[3], Text::literal("B"));
            assert_eq!(settings(&format!("suffix_color={tag}")).1, hex);
        }
    }

    #[test]
    fn overrides_and_literal_braces() {
        assert_eq!(
            settings("suffix = News\nsuffix_color=#123abc\ninterval_minutes=2"),
            ("News", "#123abc", Duration::from_secs(120))
        );
        assert_eq!(
            message("News", "red", "{unknown}").children[2],
            Text::literal("{unknown}")
        );
    }
}
