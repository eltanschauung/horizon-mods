# Magic Brooms for Horizon

**Original mod and assets by Iced Fox Studios.** This port uses Magic Brooms
3.0.0 for Minecraft Forge 1.18.2. The converted assets are included with
permission. See [NOTICE](NOTICE) for attribution.

Run `cargo-horizon-mod build` from `content/` to package the checked-in assets.
To regenerate the content from the original JAR, run
`python3 tools/assemble.py /path/to/magic-brooms-forge-1.18.2-3.0.0.jar`.
The resulting package registers as `horizon_magic_brooms`. The published
Horizon integration provides flight and assembly. The Lunatic SDK supplies
Broom Mastery hover and bench storage and repairs.

Use a broom item to place it, right-click the placed broom to mount, and
sneak-right-click it to retrieve it. Move with the normal directional
controls, hold jump to climb, and hold sprint to descend. Sneak dismounts.
Use a scroll from the matching family while mounted to cast it. With Broom
Mastery III or higher, tap jump to brake and hover, then press jump again to
resume flight.

Broom Mastery I unlocks assembly. The bench accepts wood, a hay bale, and
optional infusion and upgrade materials. Use an empty hand to collect
the output.

Place a finished broom on an empty bench by right-clicking while holding it.
Anyone can retrieve it with an empty hand. With Broom Mastery III or higher,
right-click the stored broom or its bench with a log or hay bale to repair
8% of maximum durability per mastery level.

The scribing table takes paper and a catalyst. The rack stores brooms and
keeps their item data.
