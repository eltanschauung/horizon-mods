fn open(game: &Game<'_>, dim: Dim) -> std::ops::ControlFlow<Result<Parked>> {
    use crate::game::gensokyo_portal as gate;
    if dim.id() == gate::ID && gate::destination(game).is_none() {
        return std::ops::ControlFlow::Break(Err("Gensokyo map unavailable".into()));
    }
    std::ops::ControlFlow::Continue(())
}
