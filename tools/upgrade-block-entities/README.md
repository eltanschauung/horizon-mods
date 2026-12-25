# Legacy block entities

Build with cargo build --locked alongside a sibling Horizon checkout at c666da0. Use a stopped, backed-up world only. Run upgrade-block-entities WORLD for a read-only count. Supply an unused sibling directory as the second argument to write a migrated copy. Allow room for the entire world. A failed conversion can leave a partial .entity-upgrade-PID sibling. Do not load that directory.

This updates legacy Block Variety frame and trash can IDs and Yukari Gap IDs in Anvil chunk block_entities. It preserves payloads and checks changed chunks after writing. It does not migrate player data or certify broader save compatibility.
