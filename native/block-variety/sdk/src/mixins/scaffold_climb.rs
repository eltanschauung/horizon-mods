// Block Variety's scaffolds, run at the head of the player's block effects after each movement tick,
// on the server and in the client's prediction alike, so the next tick moves by the velocity set here.
//
// The solid scaffolds (the factory scaffold, the large one and the metal ones) are climbed as if a
// ladder hung on them: a player touching one at their feet climbs it. Pushing against it (or jumping)
// goes up at a ladder's speed, sneaking holds on, and otherwise they slide down no faster than on a
// ladder. Walking past one on the ground isn't slowed.
//
// The transparent scaffold is walked into (it has no collision) and works as scaffolding: a player in
// one, or standing on top of one, stays where they are, jumping goes up and sneaking goes down.
fn scaffold_climb(world: &mut MotionWorld<'_, '_, '_>) {
    // A ladder's climb: 0.2 up, less a tick of gravity and drag, as the next tick moves.
    const UP: f64 = (0.2 - 0.08) * 0.98;
    // A ladder's slowest slide down.
    const SLIDE: f64 = -0.15;
    const TRANSPARENT: &str = "block_variety:chisel_technical_scaffoldtransparent";
    fn solid(name: &str) -> bool {
        let Some(id) = name.strip_prefix("block_variety:") else { return false };
        id == "chisel_technical_scaffold"
            || id == "chisel_technical_new_scaffoldlarge"
            || (id.starts_with("chisel_metals_") && id.ends_with("_scaffold"))
    }
    let (x, y, z, width, on_ground, pushing, jumping) = {
        let player = &world.player;
        if player.flying || player.spectator {
            return;
        }
        (
            player.position.x,
            player.position.y,
            player.position.z,
            player.dimensions.width as f64 / 2.0,
            player.ground.on_ground,
            player.collision.horizontal,
            player.jumping,
        )
    };
    // Inside a transparent scaffold: one at the feet, or just under them when standing on its top.
    let mut inside = false;
    'inside: for by in [y.floor() as i32, (y - 0.001).floor() as i32] {
        for bx in (x - width).floor() as i32..=(x + width - 1e-7).floor() as i32 {
            for bz in (z - width).floor() as i32..=(z + width - 1e-7).floor() as i32 {
                let state = world.block(BlockPos::new(bx, by, bz));
                if world.assets.registry.state(state).is_some_and(|s| s.name == TRANSPARENT) {
                    inside = true;
                    break 'inside;
                }
            }
        }
    }
    if inside {
        let player = &mut *world.player;
        player.fall_distance = 0.0;
        if player.jumping {
            player.velocity.y = player.velocity.y.max(UP);
        } else if player.shift_key_down {
            player.velocity.y = SLIDE;
        } else {
            // Held in place, and on its footing as on a floor.
            player.velocity.y = 0.0;
            player.ground.on_ground = true;
        }
        return;
    }
    if on_ground && !pushing && !jumping {
        return;
    }
    let half = width + 0.01;
    let feet = y.floor() as i32;
    let mut touching = false;
    'find: for bx in (x - half).floor() as i32..=(x + half).floor() as i32 {
        for bz in (z - half).floor() as i32..=(z + half).floor() as i32 {
            let state = world.block(BlockPos::new(bx, feet, bz));
            if world.assets.registry.state(state).is_some_and(|s| solid(&s.name)) {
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
