# Custom Books API

The API adds book buttons to the personal survival inventory. **Disable Inventory Recipe Book**
defaults to on. Turn it off in the mod settings to show the recipe book alongside custom books.
Crafting tables, furnaces and modded container screens retain their own books.

## Register a book

Declare `custom_books_api = "^0.1"` in your SDK package's `[dependencies]`. In a native
support module, import `crate::game::recipe_book::custom_books::{self, Appearance, Book}`.
Register once from a `HEAD` mixin targeting `Game::draw_recipe_book` with priority above 100.
Lunatic's magic book is a working example of the integration.

Call `custom_books::register` with your namespaced book ID and a `Book` containing these callbacks.

- `appearance` returns the current tooltip label, RGB color and HUD sprite ID. Return `None`
  to hide the button. Use a texture stitched into the HUD atlas.
- `press` opens or toggles the book. The consumer owns the screen or page it opens.
- `is_open` reports whether the book's page is open.
- `close` closes the book when the player switches to another book.

The API orders buttons by ID with three GUI pixels between them. Extra buttons wrap below
the inventory. It releases its registry lock before calling any provider.
