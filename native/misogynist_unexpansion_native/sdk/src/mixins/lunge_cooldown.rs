// Lunge throws its spear's holder forward at most once a second: a jab before then still
// stabs, without the dash (nor Lunge's hunger and wear).
fn lunge_cooldown(game: &crate::game::Game<'_>) -> core::ops::ControlFlow<()> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<HashMap<i32, Instant>>> = Mutex::new(None);
    let lunge = game
        .held()
        .is_some_and(|s| s.all_enchantments().iter().any(|(id, _)| id.to_string() == "minecraft:lunge"));
    if !lunge {
        return core::ops::ControlFlow::Continue(());
    }
    let who = game.own_entity_id();
    let now = Instant::now();
    let Ok(mut last) = LAST.lock() else {
        return core::ops::ControlFlow::Continue(());
    };
    let last = last.get_or_insert_with(HashMap::new);
    match last.get(&who) {
        Some(at) if now.duration_since(*at) < Duration::from_secs(1) => core::ops::ControlFlow::Break(()),
        _ => {
            last.insert(who, now);
            core::ops::ControlFlow::Continue(())
        }
    }
}
