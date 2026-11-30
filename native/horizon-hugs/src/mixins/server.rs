fn handle_hug(
    game: &mut Game<'_>,
    conn: u32,
    id: i32,
    hand: Hand,
) -> ::core::ops::ControlFlow<Result<bool, ActionRefused>> {
    match crate::game::horizon_hug_feedback::interact(game, conn, id, hand) {
        Some(consumed) => ::core::ops::ControlFlow::Break(Ok(consumed)),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
