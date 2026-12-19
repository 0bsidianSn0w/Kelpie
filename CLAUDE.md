# Kelpie

A launcher for jailbroken Kindles that shows KUAL extensions and scriptlets together, and can take
scriptlets out of the library. See README.md.

- Look and app structure follow `../jellied-eel`, `../elver` and `../liberations` (Rust, plain X11, one
  thread owns `App`, slow work comes back as `Msg::Done`). Released through `../ididathing`.
- Library facts from Jellied Eel apply: a library entry runs `sh_integration_launcher`, home comes back
  when the script ends (so `launch.sh` waits), and writing to a `.sh` in `documents` drops it from the
  library for ~15 s.
- Public at `github.com/0bsidianSn0w/Kelpie` (remote `github`, the user's key; `core.sshCommand` picks it
  for github.com). Released in ididathing; KPM only upgrades to a higher version.

## Facts found (sh_integration and KUAL)
- KindleModding/sh_integration has **no licence**: facts only, no code. Headers are read from the first 6
  lines (`\r` ends a line too): `# Name: `, `# Author: `, `# Icon: ` (`data:` or absolute path),
  `# UseHooks`, `# DontUseFBInk`. Scripts run as root: `sh -l "path"`, or for hooks
  `sh -l -c 'source path; on_run'`. With FBInk, output goes to the screen through `fbink -y 5 -r`.
- UseHooks: `on_install` runs when the library adds the file, `on_remove` when it leaves `documents`.
  So Kelpie never moves one out (`scriptlet::may_move`).
- Some scriptlets only work from `documents`. `KNOWN` in `src/scriptlet.rs` lists them (Jobman relaunches itself
  from `documents/jobman.sh`); add any others found there. `doubt()` reads a script for signs it depends on
  where it is (its own documents path, `dirname "$0"`, its `.sdr`) and Kelpie warns before hiding those.
  `kelpie list` prints both verdicts, for checking real scriptlets for false alarms.
- The library opens a scriptlet with `lipc-set-prop com.lab126.appmgrd start
  app://tech.hackerdude.shell_integration.launcher/<url-encoded path>`. An app that takes over (Jobman starts
  `com.lab126.webview`) has the launcher stopped, and closing it goes home; so does an app with its own window
  (Jellied Eel) as it exits. Kelpie keeps running behind, and `kindle::Watch` reopens `documents/Kelpie.sh`
  then. Going home while something still runs leaves Kelpie be.
- KUAL: kual-next is GPL-3 (fine, Kelpie is too), KUALA is CC0. Formats are in `src/kual.rs`.
- Discord wasn't read: it needs an account.

## Places
- `/mnt/us/kelpie/{app,scriptlets,off,settings.json}`, `/var/local/kelpie` (socket), `/var/tmp/kelpie`
  (the running copy and its log). Kelpie's own scriptlet carries `# Kelpie scriptlet` and isn't listed.
- Uninstalling moves Kelpie-only scriptlets back into `documents`; turned-off ones and settings stay.

## Testing
- `cargo test`; `kelpie mockups DIR` (check at 600x744).
- Emulator: `~/.cache/jellied-eel/eink-emulator`, on a copy of `machines/kt4` with `--ssh-port 2232
  --wifi-ssh-port 2233` (see ../jellied-eel/CLAUDE.md). Start Kelpie from the library, not over SSH
  during boot, or the home screen covers it. The first tap after a while is sometimes lost.
- Tried there (0.1.0), with a test KUAL extension (both kinds of item, a submenu, `if`, `checked`,
  `refresh`, a trailing comma) and test scriptlets: first-run tidy, covers, live output with `\r`
  progress, Stop, quiet KUAL items going back by themselves, exit codes, hand-over (`exitmenu`),
  background (`DontUseFBInk`) notices, UseHooks run and refusal, long press, keyboard, shelves, pins,
  ask first, Recent across restarts, uninstall returning hidden scriptlets. `tap X Y --hold 1.0` holds.
