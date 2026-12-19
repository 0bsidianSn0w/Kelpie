Kelpie: KUAL extensions and scriptlets in one launcher, for jailbroken Kindles

Installing without KPM: copy the "documents" and "kelpie" folders onto the Kindle's USB drive, eject it,
and open "Kelpie" from the library.

Kelpie lists what KUAL lists (the extensions folder) and every scriptlet in documents. A scriptlet can also
live in Kelpie only, out of the library, or be turned off. On the USB drive:
  kelpie/scriptlets/     scriptlets that are in Kelpie only, as they were in documents
  kelpie/off/            scriptlets that are turned off
  kelpie/settings.json   shelves, pins and what ran recently
A scriptlet that sets itself up ("# UseHooks") always stays in the library, as taking it out would undo it.

Kelpie runs things as root, as KUAL and the library do: only run what you trust.

To remove Kelpie when it was installed over USB, run uninstall.sh in kelpie/app on the Kindle. Scriptlets
that were in Kelpie only go back to documents.

Kelpie is free software under the GNU General Public License, version 3 or later. Its source code is in
source.tar.gz beside this file.
