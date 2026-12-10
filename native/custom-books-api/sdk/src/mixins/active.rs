fn active_book(game: &Game<'_>) -> std::ops::ControlFlow<Option<BookType>> {
    if custom_books::personal_inventory(game) && mod_custom_books_api::disable_recipe_book() {
        return std::ops::ControlFlow::Break(None);
    }
    std::ops::ControlFlow::Continue(())
}
