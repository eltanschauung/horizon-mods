// A virtual one-block-wide exit preserves Horizon's collision resolution,
// tickets and passenger handling without building an obsidian frame.
fn exit(plan: &Plan) -> std::ops::ControlFlow<Option<(BlockPos, FoundRectangle)>> {
    // Spectators also check for an existing exit before starting a trip.
    if (plan.end && plan.dim == Dim::Overworld) || plan.dim.id() == crate::game::gensokyo_portal::ID
    {
        let p = plan.approximate;
        return std::ops::ControlFlow::Break(Some((
            p,
            FoundRectangle {
                min_corner: p,
                axis1_size: 1,
                axis2_size: 2,
            },
        )));
    }
    std::ops::ControlFlow::Continue(())
}
