#!/bin/bash
# Makes the site, with the page that installs the kit with one button, in dist/page/, from the files of tools/release.sh.
# Run that first. The pages themselves are made by tools/site.mjs.
# To try it: python3 -m http.server 8000 --bind 127.0.0.1 --directory dist/page, then http://localhost:8000/ in Chrome or Edge
#
# The same button is for the first time and for an update, so the settings (nvs, 0x9000 to 0xDFFF) are never written. Neither
# are the places after the program, with the pictures. Written are two files:
#   -start    the bootloader and the partition table, up to 0x8FFF
#   -program  otadata (empty: start app0, also if the program before was in app1) and the program, from 0xE000 on
set -e
cd "$(dirname "$0")/.."
dist=$PWD/dist
page=$dist/page
# VERSION: that of the files, if they are not from this source
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' firmware/Cargo.toml | head -1 | tr -d '\r')}
# Pinned, and served from the page itself: what writes to the devices must not change without us
tools=esp-web-tools-10.5.2.tgz
sum=35681b4f1910a95f51a592ad9701f059ff60d2902ad94df9e1ad7ee59ab6b7ca
sha() { sha256sum "$@" 2> /dev/null || shasum -a 256 "$@"; }
rm -rf "$page"
mkdir -p "$page"
[ -f "$dist/$tools" ] || curl -fsSL "https://registry.npmjs.org/esp-web-tools/-/$tools" -o "$dist/$tools"
[ "$(sha "$dist/$tools" | cut -c1-64)" = $sum ] || { rm -f "$dist/$tools"; echo "$tools is not the one we know"; exit 1; }
tar -xzf "$dist/$tools" -C "$page" package/dist/web package/LICENSE
mv "$page/package/dist/web" "$page/esp-web-tools"
mv "$page/package/LICENSE" "$page/esp-web-tools/"
rm -r "$page/package"
one() { # name, chip, where its bootloader begins
    local full=$dist/m5-switchbot-kit-$1.bin
    [ -f "$full" ] || { echo "$full not found: run tools/release.sh first"; exit 1; }
    # The table of partitions must be the one that these addresses are for
    [ "$(tail -c +$((0x8000 + 1)) "$full" | head -c 2 | od -An -tx1 | tr -d ' \n')" = aa50 ] || { echo "$full: no partition table"; exit 1; }
    head -c $((0x9000)) "$full" | tail -c +$(($3 + 1)) > "$page/$1-start.bin"
    tail -c +$((0xE000 + 1)) "$full" > "$page/$1-program.bin"
    [ -z "$(head -c $((0x2000)) "$page/$1-program.bin" | LC_ALL=C tr -d '\377' | head -c 1 | od -An -tx1)" ] || { echo "$full: otadata is not empty"; exit 1; }
    # The kit does not speak Improv, so do not wait for it. install.js decides about erasing; the prompt is for the case that the
    # window of ESP Web Tools itself is used: without it, everything would be erased each time
    cat > "$page/$1.json" << END
{
  "name": "m5-switchbot-kit",
  "version": "$version",
  "new_install_prompt_erase": true,
  "new_install_improv_wait_time": 0,
  "builds": [
    {
      "chipFamily": "$2",
      "parts": [
        { "path": "$1-start.bin", "offset": $(($3)) },
        { "path": "$1-program.bin", "offset": $((0xE000)) }
      ]
    }
  ]
}
END
}
one atom-matrix ESP32 0x1000
one atoms3r ESP32-S3 0x0
one esp32-devkit ESP32 0x1000
node tools/site.mjs "$page"
# What install.js begins with
f=$(sed -n "s|^import .\./\(esp-web-tools/[^']*\).*|\1|p" web/install.js)
[ -n "$f" ] && [ -f "$page/$f" ] || { echo "install.js needs a file that is not there: $f"; exit 1; }
cd "$page"
sha ./*.bin > SHA256SUMS
ls -l
