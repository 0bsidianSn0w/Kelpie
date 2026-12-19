# Kelpie

KUAL's better-looking cousin: one launcher on a jailbroken Kindle for both KUAL extensions and scriptlets.

## Ideas so far

- **One list for both kinds.** A KUAL `menu.json` item and a scriptlet `.sh` both become an *action* with a
  name, a source and a shelf. KUAL extensions keep their nested menus, but can be flattened or have single
  items pinned.
- **Hide scriptlets from the library.** A "Kelpie only" scriptlet lives in `/mnt/us/kelpie/scriptlets`
  instead of `documents/`, so the library never lists it. Showing it again moves it back. Kelpie itself is
  the one scriptlet left on the home screen, plus a KUAL entry.
- **Shelves and pins** to group actions (Reading, System, Network…), with a search box.
- **Live output** while an action runs, kept in Recent.
- **First-run tidy-up** that offers to move library scriptlets into Kelpie.

## Mock-ups

`docs/mockups/` holds the design canvas (Home, a shelf, inside a KUAL extension, item details, running,
first-run tidy, and a Library tab listing every scriptlet, in the library or not). They follow the "Quiet" look of `../jellied-eel`.
