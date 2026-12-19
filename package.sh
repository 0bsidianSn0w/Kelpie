#!/bin/sh
# Builds everything and leaves in dist/ a package for KPM, and a zip to copy to a Kindle over USB.
set -eu
cd "$(dirname "$0")"
target=armv7-unknown-linux-musleabihf
jobs=${JOBS:-2}
# Without these, the paths of whoever builds it, user name and all, end up in the program.
nice cargo build -j "$jobs" --release --target $target --config "target.$target.rustflags=['--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo', '--remap-path-prefix=$(rustc --print sysroot)=/rust', '--remap-path-prefix=$HOME=/home']"
nice cargo build -j "$jobs"
version=$(target/debug/kelpie version)
rm -rf build dist
usb=build/usb
app=$usb/kelpie/app
mkdir -p $app/licences $usb/documents dist
cp target/$target/release/kelpie package/launch.sh package/uninstall.sh package/README.txt $app/
cp LICENSE assets/fonts/OFL-* $app/licences/
cargo metadata --format-version 1 --filter-platform $target | python3 -I tools/licences.py > $app/licences/libraries.txt
# The licence says that whoever gets the program gets this too.
git ls-files -z --cached --others --exclude-standard | tar --null --owner=0 --group=0 -T - -czf $app/source.tar.gz
sha256sum < $app/kelpie | cut -c1-16 > $app/BUILD

target/debug/kelpie icon build/icon.png
awk -v icon="$(base64 -w0 build/icon.png)" '{ i = index($0, "@ICON@"); if (i) $0 = substr($0, 1, i - 1) icon; print }' package/scriptlet.sh > $usb/documents/Kelpie.sh
chmod 755 $app/*.sh $app/kelpie $usb/documents/*.sh
(cd $usb && bsdtar -a -cf "../../dist/kelpie_${version}_usb.zip" *)

# KPM unpacks this into its own folder, and install.sh puts the rest where it goes.
kpm=build/kpm
cp -r $app $kpm
cp -r $usb/documents $kpm/
install -m 755 package/install.sh $kpm/
# No list of platforms means all of them. KPM leaves out a package whose list it doesn't match
# without a word.
cat > $kpm/manifest.json <<M
{
  "manifest_version": 2,
  "id": "kelpie",
  "name": "Kelpie",
  "author": "awkgnu",
  "description": "KUAL extensions and scriptlets in one launcher, with scriptlets kept out of the library if you like.",
  "version": [$(echo "$version" | tr . ,)],
  "dependencies": [],
  "supported_platforms": null
}
M
(cd $kpm && tar --owner=0 --group=0 -czf "../../dist/kelpie_${version}.kpkg" *)
ls -l dist
