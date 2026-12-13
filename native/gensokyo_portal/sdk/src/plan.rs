fn route(mut plan: Plan, game: &Game<'_>, entry: BlockPos) -> Plan {
    use crate::game::gensokyo_portal as gate;
    if gate::torii(game, (entry.x, entry.y, entry.z)) {
        if let Some(dim) = Dim::extra(gate::ID) {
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
