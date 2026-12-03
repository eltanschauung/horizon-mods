# MVS Placement

Install this SDK companion alongside Moog's Voyager Structures (`mvs` 0.1.0).
It applies an elevation cap to the structures listed in
[`height_excluded.rs`](sdk/src/height_excluded.rs). The list was checked against
the template palettes and the dimensions of each variant, including attached
pieces. Every listed structure fits within 9 blocks along each axis and has no
snow, powder snow or ice blocks. The cap defaults to Y 128. To set it explicitly,
create `config/mvs-placement.json` under the server or client's Horizon game
directory and reopen the world.

```json
{
  "max_height": 128
}
```

The companion applies the cap through Horizon's existing Moogs elevation rule
and retains lower caps already present in structure data. It removes rare and
small tower wells from the shared well set when their dedicated sets are loaded.
The rest of the structure definitions, pools, processors and loot remain in the
MVS content pack. Existing generated chunks are unchanged.
