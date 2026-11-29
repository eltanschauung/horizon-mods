// Block Variety's transparent scaffold is climbed as a ladder is, from beside it: it is solid, so a
// player can't walk into it as into vanilla scaffolding, but one touching it at their feet while
// pushing against it, jumping or off the ground climbs it (pushing goes up, sneaking holds on).
// Walking past it on the ground stays at full speed.
fn scaffold_climb(world: &mut MotionWorld<'_, '_, '_>) -> std::ops::ControlFlow<Result<bool>> {
    const CLIMBED: &str = "block_variety:chisel_technical_scaffoldtransparent";
    let player = &world.player;
    if player.flying || (player.ground.on_ground && !player.collision.horizontal && !player.jumping) {
        return std::ops::ControlFlow::Continue(());
    }
    let (x, y, z) = (player.position.x as f64, player.position.y as f64, player.position.z as f64);
    let half = player.dimensions.width as f64 / 2.0 + 0.01;
    let feet = y.floor() as i32;
    for bx in (x - half).floor() as i32..=(x + half).floor() as i32 {
        for bz in (z - half).floor() as i32..=(z + half).floor() as i32 {
            let state = world.block(BlockPos::new(bx, feet, bz));
            if world.assets.registry.state(state).is_some_and(|s| s.name == CLIMBED) {
                world.player.on_climbable = true;
                return std::ops::ControlFlow::Break(Ok(true));
            }
        }
    }
    std::ops::ControlFlow::Continue(())
}
