# Gensokyo Portal

Close the template before starting the host. Put a Horizon 26.3 save named
`Gensokyo` beside the host world or under `saves/Gensokyo` in the server's
working directory. In singleplayer open a different world in the same saves
folder. Multiplayer clients only need the mod.

The first successful host startup copies the template Overworld's region,
entity and POI files into `dimensions/gensokyo_portal/gensokyo` in the host
save. Allow space for a full copy per world. The host keeps its own players,
rules and clock. The import records the template world spawn and never
refreshes automatically. Back up the imported dimension with the host save.
Unmapped chunks are void.

Place a donation box two blocks from the center of the opening, level with
the pillar bases, on either side of a north/south or east/west frame.
A powered torii in any other dimension leads to Gensokyo's recorded spawn.
Build a second torii in Gensokyo for the journey home. Players return to
their own valid Overworld respawn point or fall back to world spawn.
Ordinary Nether portals are unchanged. If the import is
unavailable the server logs a warning and the torii stays inactive. Check
the template, available storage and spawn chunk, then restart the host.
An existing import takes precedence even if the template has been removed.

## Hostile mobs

The integrated or dedicated server creates `config/gensokyo_portal.cfg`
at startup. Set `disable_vanilla_hostile_mobs = false` and reopen the
world or restart the server to restore vanilla monster spawning in Gensokyo.
The default is `true`. Other dimensions, modded mobs and saved entities
are unaffected.
