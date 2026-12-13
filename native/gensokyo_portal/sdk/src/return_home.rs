// Walking and spectator travel normally hand the Nether plan to the exit
// builder. Use the existing End departure route instead, without credits.
// A None plan already follows this route (including mounted passengers).
fn return_home(
    game: &mut Game<'_>,
    conn: u32,
    target: Dim,
    plan: Option<Plan>,
) -> std::ops::ControlFlow<()> {
    if game.dim.id() != crate::game::gensokyo_portal::ID
        || target != Dim::Overworld
        || !plan.is_some_and(|p| p.end)
    {
        return std::ops::ControlFlow::Continue(());
    }
    let (_, point) = game.end_departure(conn);
    game.start_server_trip(conn, Dim::Overworld, None, false);
    game.trip_respawn(conn, point.filter(|p| p.dim == Dim::Overworld));
    std::ops::ControlFlow::Break(())
}
