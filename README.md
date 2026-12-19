# Kelpie

KUAL's better-looking cousin: one launcher on a jailbroken Kindle for both KUAL extensions and scriptlets.

## What it does

- **One list for both kinds.** KUAL's extensions (`/mnt/us/extensions/*/config.xml` and their `menu.json`)
  and scriptlets (`.sh` files with `# Name:` headers) show together, under Home's shelves, an A–Z list
  (All), Recent and a Library tab. KUAL's menus keep their nesting, conditions (`if`), priorities, `KUAL.cfg`
  and collating of menus with the same name.
- **Scriptlets out of the library.** A scriptlet can be *in the library and Kelpie*, *Kelpie only* (moved to
  `/mnt/us/kelpie/scriptlets`, so the library no longer lists it) or *turned off* (`/mnt/us/kelpie/off`).
  Moving one back puts it where it was. One with `# UseHooks` always stays, as leaving `documents` would run
  its `on_remove`; so do scriptlets known to work only from there (Jobman). Kelpie also reads each scriptlet
  for signs it depends on where it is, and warns before hiding one. On first run Kelpie offers to tidy the
  library, with nothing ticked.
- **Covers.** A scriptlet's `# Icon:` (a `data:` picture or a path) is its cover, as in the library.
- **Live output.** A scriptlet that shows its output (the usual kind) or a KUAL item that stays in the
  menu runs on a page that fills as it prints, with Stop (the whole process group, politely then not).
  Output arrives in batches of ~0.4 s, as e-ink can't keep up with more. The end of it is kept in Recent.
  A KUAL item that leaves the menu (`exitmenu`) runs with Kelpie gone, and Kelpie waits for it.
  A `# DontUseFBInk` scriptlet (usually an app with its own window) runs in the background.
- **Shelves, pins and asking first.** Hold anything for its page: its shelf, pinned to Home (up to eight)
  and whether to ask before running. Things on no shelf of yours sit on "Scriptlets" or "KUAL extensions".
- Three looks, as in `../jellied-eel` and `../elver`.

Kelpie runs things as root, as KUAL and the library do. It has no network of its own.

## Building

`cargo test`, then `./package.sh` for `dist/kelpie_VERSION.kpkg` (KPM) and `dist/kelpie_VERSION_usb.zip`.
`kelpie mockups DIR` draws every page in every look from a made-up Kindle; `kelpie list` prints what it finds
(`KELPIE_HOME` points it at a stand-in USB drive off the Kindle).

## Mock-ups

`docs/mockups/` holds the first design canvas, from before the app was built.
