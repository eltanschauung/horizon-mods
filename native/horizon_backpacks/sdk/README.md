# Backpacks

A simple backpack for [Horizon](https://playhorizon.dev): 54 slots, like a double chest, with no upgrade slots.

- **Craft it** from string, leather and a chest: string, leather, string / string, chest, string / three leather.
- **Right-click** it to open it.
- **Wear it** in one of [Curios Horizon](https://github.com/eltanschauung/horizon-mods/tree/main/native/curios-horizon)'s back slots. It shows on your back, and **B** opens it. With something that opens in both back slots, B opens the first and Sneak + B the second.
- Its items stay in it. It doesn't go inside another backpack or a shulker box.

[Alice Dolls Restringed](https://playhorizon.dev/mods/alice_dolls_native)' Russia and Moscow dolls open from your back with the same key.

## Building

With Rust 1.95 and `cargo-horizon-mod`, from this folder: `cargo test --lib`, then `cargo horizon-mod build`. Pinned to Horizon `1db5e59`.

## Licence

MIT (`LICENSE`). Its look is boxes in vanilla's own textures. It does what the basic backpack of Sophisticated Backpacks (P3pp3rF1y) does and is crafted as it, but none of that mod's code or art is used.
