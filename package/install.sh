#!/bin/sh
# Run by KPM, in the package's folder.
# A copy installed over USB would be opened instead of this one. Settings and scriptlets are elsewhere.
rm -rf /mnt/us/kelpie/app
mkdir -p /mnt/us/kelpie
# Copying it again makes the Kindle drop it from the library and index it afresh, so only copy it
# if it changed.
s=/mnt/us/documents/Kelpie.sh
cmp -s documents/Kelpie.sh $s || cp documents/Kelpie.sh $s || exit 1
echo "Kelpie is in your library."
