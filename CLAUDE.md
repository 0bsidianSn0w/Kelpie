# Kelpie

A launcher for jailbroken Kindles that shows KUAL extensions and scriptlets together, and can hide
scriptlets from the library. Planning stage: see README.md and `docs/mockups/`.

- Look and app structure are to follow `../jellied-eel`, `../elver` and `../liberations` (Rust, plain X11,
  one thread owns `App`). Released through `../ididathing`.
- Library facts from Jellied Eel apply: a library entry runs `sh_integration_launcher`, home comes back
  when the script ends, and writing to a `.sh` in `documents` drops it from the library for ~15 s.
