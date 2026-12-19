#!/bin/sh
# Name: Kelpie
# Author: awkgnu
# DontUseFBInk
# Icon: data:image/png;base64,@ICON@
# Kelpie scriptlet
app=/mnt/us/kelpie/app/launch.sh
[ -f $app ] && exec sh $app
exec /var/local/kmc/bin/kpm launch kelpie
