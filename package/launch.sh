#!/bin/sh
# Opens Kelpie, or brings it back if it's already open.
#
# It runs from a copy in /var/tmp. Run from the USB drive, it would crash when the drive is
# handed to a computer or the app is updated.
#
# This ends when Kelpie does. If it ended sooner, the Kindle would put its home screen in front.
umask 022
from=$(cd "$(dirname "$0")" && pwd)
cd / || exit 1
to=/var/tmp/kelpie
# One that is a link, or that somebody else owns, could be anything.
if [ ! -O $to ] || [ -L $to ] || ! cmp -s "$from/BUILD" $to/BUILD; then
    [ -x $to/kelpie ] && [ -O $to ] && $to/kelpie stop
    rm -rf $to
    mkdir $to && cp "$from/kelpie" $to/ && chmod 755 $to/kelpie && cp "$from/BUILD" $to/ || {
        rm -rf $to
        echo "There isn't enough free memory to open Kelpie."
        exit 1
    }
fi
setsid $to/kelpie app </dev/null >$to/log 2>&1 &
wait $!
