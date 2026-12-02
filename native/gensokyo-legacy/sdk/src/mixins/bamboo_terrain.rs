fn bamboo_terrain(
    data: &Arc<GeneratorData>,
    seed: i64,
    region: &mut [ProtoChunk; 9],
) -> std::ops::ControlFlow<Result<(), GeneratorError>> {
    if let Err(error) = bamboo_grove::decorate(data, seed, region) {
        return std::ops::ControlFlow::Break(Err(error));
    }
    std::ops::ControlFlow::Continue(())
}
