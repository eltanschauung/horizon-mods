fn lost_bamboo_shape(
    state: &crate::chunk::BlockState,
) -> std::ops::ControlFlow<io::Result<Option<DynamicSupport>>> {
    if matches!(
        state.name.as_str(),
        "horizon_gensokyo_legacy:bamboo_of_the_lost"
            | "horizon_gensokyo_legacy:bushy_bamboo_of_the_lost"
    ) {
        let mut vanilla = state.clone();
        vanilla.name = "minecraft:bamboo".into();
        return std::ops::ControlFlow::Break(DynamicSupport::from_state(&vanilla));
    }
    std::ops::ControlFlow::Continue(())
}
