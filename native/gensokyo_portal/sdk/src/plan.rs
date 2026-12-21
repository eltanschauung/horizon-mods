fn route(mut plan: Plan, game: &Game<'_>, entry: BlockPos) -> Plan {
    use crate::game::gensokyo_portal as gate;
    if gate::torii(game, (entry.x, entry.y, entry.z)) {
        if game.dim.id() == gate::ID {
            // The End-style plan gives nonplayers the shared spawn, and
            // lets passenger transfers use the normal player respawn path.
            let [x, y, z] = game.level.world_spawn.unwrap_or_else(|| {
                game.spawn.map_or([0, 64, 0], |s| {
                    [s.x.floor() as i32, s.y.floor() as i32, s.z.floor() as i32]
                })
            });
            return Plan::end_portal(Dim::End, Dim::Overworld, BlockPos::new(x, y, z), plan.width, plan.height);
        } else if let Some(dim) = Dim::extra(gate::ID) {
            plan.dim = dim;
            if let Some([x, y, z]) = gate::destination(game) {
                plan.approximate = BlockPos::new(x, y, z);
                plan.entry_x_axis = true;
                plan.offset = Vec3::new(0.5, 0., 0.);
            }
        }
    }
    plan
}
