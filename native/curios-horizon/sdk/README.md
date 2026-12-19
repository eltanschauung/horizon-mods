# Curios Horizon

Curios Horizon adds accessory slots to the survival inventory in a column on the left. Turn off **Show Accessories Beside Inventory** in the mod settings to use the Accessories button instead. The `/curios` command opens the separate menu in either layout. Both views equip the same saved items and the dedicated server validates each transfer.

## Server settings

The server creates `config/curios_horizon/slots.toml`. All eleven slots are enabled by default, and slots missing from an older file are too. Set a slot to `false` to remove it from the menu and suspend its effects. Changes apply on reload. The player's item stays in its saved slot until the slot is enabled again. Enabled accessories join the normal death-drop list when Keep Inventory is off. Disabled accessories stay in the save.

## Mod API

1. Add your item to the appropriate item tag. For instance, to register a ring, ship `data/curios/tags/item/ring.json` containing `{"values":["example:my_ring"]}`. The slot names are `curio`, `head`, `necklace`, `back`, `bracelet`, `ring`, `belt`, `feet`, `charm`, and `heart`. There are two Back slots (`back` and `back_2` in `slots.toml`), and both take `curios:back` items; read them as `Slot::Back` and `Slot::Back2`. The generic Curio slot accepts items in any of those tags. The `curios:curio` tag makes an item eligible for every slot. An item tagged `curios:bound` can't be taken out of its slot and stays in it through death; your mod puts it there.
2. Use the public SDK interface in [src/api.rs](src/api.rs). For independently built native packages, include the small API module in your crate. It uses stable, typed Horizon attachment keys. Check that Curios Horizon is loaded if you support it as an optional dependency.
3. In your own server-side gameplay hooks, call `curios::equipped(host, player, curios::Slot::Ring)` and inspect the returned stack. The same read works against the client copy after synchronization. Curios Horizon holds the equipment. The item-owning mod implements and removes its own effects.

## Attribution

The slot and screen sprites come from [Curios API, branch 26.x](https://github.com/TheIllusiveC4/Curios/tree/26.x) at `103982397af5f622790f3799b72724085d6dbcd0`. Curios is copyright C4 and contributors. The original notices and LGPL terms are in [LICENSE](LICENSE), [COPYING](COPYING), and [COPYING.LESSER](COPYING.LESSER).
