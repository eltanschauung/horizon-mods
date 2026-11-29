// Block Variety's solid scaffolds (the factory scaffold, the large one and the metal ones) are climbed
// as if a ladder hung on them: a player touching one at their feet climbs it. Pushing against it (or
// jumping) goes up at a ladder's speed, sneaking holds on, and otherwise they slide down no faster
// than on a ladder. Walking past one on the ground isn't slowed. (The transparent scaffold is climbed
// from inside instead, through the climbable tag.)
// Runs at the head of the player's block effects, after each movement tick, on the server and in
// the client's prediction alike, so the next tick moves by the climbing velocity.
fn scaffold_climb(world: &mut MotionWorld<'_, '_, '_>) {
    // A ladder's climb: 0.2 up, less a tick of gravity and drag, as the next tick moves.
    const UP: f64 = (0.2 - 0.08) * 0.98;
    // A ladder's slowest slide down.
    const SLIDE: f64 = -0.15;
    fn climbed(name: &str) -> bool {
        let Some(id) = name.strip_prefix("block_variety:") else { return false };
        id == "chisel_technical_scaffold"
            || id == "chisel_technical_new_scaffoldlarge"
            || (id.starts_with("chisel_metals_") && id.ends_with("_scaffold"))
    }
    let player = &world.player;
    if player.flying || player.spectator {
        return;
    }
    if player.ground.on_ground && !player.collision.horizontal && !player.jumping {
        return;
    }
    let (x, y, z) = (player.position.x, player.position.y, player.position.z);
    let half = player.dimensions.width as f64 / 2.0 + 0.01;
    let feet = y.floor() as i32;
    let mut touching = false;
    'find: for bx in (x - half).floor() as i32..=(x + half).floor() as i32 {
        for bz in (z - half).floor() as i32..=(z + half).floor() as i32 {
            let state = world.block(BlockPos::new(bx, feet, bz));
            if world.assets.registry.state(state).is_some_and(|s| climbed(&s.name)) {
                touching = true;
                break 'find;
            }
        }
    }
    if !touching {
        return;
    }
    let player = &mut *world.player;
    player.fall_distance = 0.0;
    let up = player.collision.horizontal || player.jumping;
    let hold = player.shift_key_down;
    let v = &mut player.velocity;
    v.y = if up {
        v.y.max(UP)
    } else if hold {
        v.y.max(0.0)
    } else {
        v.y.max(SLIDE)
    };
}
