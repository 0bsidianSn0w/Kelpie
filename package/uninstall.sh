#!/bin/sh
# Removes Kelpie. KPM runs it too, with "upgrade" when a new version is about to replace this.
here=$(cd "$(dirname "$0")" && pwd)
to=/var/tmp/kelpie
[ -x $to/kelpie ] && $to/kelpie stop
rm -rf $to
[ "$1" = upgrade ] && exit 0
s=/mnt/us/documents/Kelpie.sh
grep -q "^# Kelpie scriptlet" $s 2>/dev/null && rm -rf $s $s.sdr
# Scriptlets Kelpie kept out of the library go back into it, or nothing would show them any more.
# One whose name is taken there stays where it is.
own=/mnt/us/kelpie/scriptlets
if [ -d $own ]; then
    cd $own && find . -name '*.sh' -type f | while read -r f; do
        d=/mnt/us/documents/${f#./}
        [ -e "$d" ] && continue
        mkdir -p "$(dirname "$d")" && mv "$f" "$d"
    done
    cd / && find $own -depth -type d -exec rmdir {} \; 2>/dev/null
fi
rm -rf /var/local/kelpie
# KPM removes its own folder.
[ "$here" = /mnt/us/kelpie/app ] && rm -rf /mnt/us/kelpie/app
# Settings and turned-off scriptlets stay, for whoever comes back.
exit 0
