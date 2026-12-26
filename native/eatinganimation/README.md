# Eating Animation

Nightly c666da0. The native SDK registers a client resource pack at the bottom
of the resource stack. A higher priority pack can replace any item definition.
The vanilla use_duration range dispatch selects a new model at 11, 21 and 27
elapsed ticks. The fallback is the original item. Enchanted golden apples
share golden apple frames. The potion keeps its original tint and bottle layer.

## Local staging

Use a fresh copy of sdk as the build input. Before packaging, run
`python stage_frames.py /path/to/pacp-2.5.4.zip /path/to/copied-sdk`.
Package the resulting copy, including its nested resource pack. The script
checks the archive hash and stages the 120 referenced sprites unchanged.
Do not package the bare source directory without this step.

Sprites come from Programmer Art Continuation Project 2.5.4 by mzovjn
(https://modrinth.com/resourcepack/pacp/version/2.5.4). The source repository
contains no PACP images. The fork records permission to embed the ZIP.
Confirm permission for separate distribution of extracted sprites before
publishing a package containing them.
