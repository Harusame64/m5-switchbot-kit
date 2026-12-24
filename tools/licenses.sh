#!/bin/bash
# Makes THIRD-PARTY-LICENSES.txt: the licenses of everything that ends up in the firmware. Run it after a change of dependencies.
# Needs cargo-about and the release builds of tools/release.sh (ESP-IDF, its components and crates are taken from there).
# Texts that none of them brings along are in tools/licenses. Runs where build.sh does; with a list made elsewhere:
#   (cd firmware && RUSTUP_TOOLCHAIN=stable cargo about generate about.hbs -o rust.txt)
#   tools/licenses.sh rust.txt
set -eo pipefail
cd "$(dirname "$0")/../firmware"
own=../tools/licenses
# Of the version that we build with, not of any other that is installed
idf=~/.espressif/esp-idf/$(sed -n 's/^ESP_IDF_VERSION *= *"\(.*\)"/\1/p' .cargo/config.toml)
[ -f "$idf/LICENSE" ] || { echo "$idf not found: build the firmware first"; exit 1; }
mdns=$(find ~/sbl-target-release -path '*managed_components/espressif__mdns/LICENSE' | sed q)
[ -n "$mdns" ] || { echo "no release build found: see tools/release.sh"; exit 1; }
std=$(find ~/.rustup/toolchains/esp -path '*src/rust/library/Cargo.lock' | sed q)
[ -n "$std" ] || { echo "the source of the Rust standard library was not found"; exit 1; }
rust=$1
if [ -z "$rust" ]; then
    rust=$(mktemp)
    RUSTUP_TOOLCHAIN=stable cargo about generate about.hbs -o "$rust"
fi
part() { # title, file
    printf '%80s\n' '' | tr ' ' =
    printf '%s\n\n' "$1"
    cat "$2"
    echo
}
all() {
    echo "m5-switchbot-kit contains the following software of others. Its own license is in LICENSE."
    echo
    echo "The runtime libraries of the compiler GCC: GPL 3 with the GCC Runtime Library Exception, which permits this use."
    echo
    part "BMI270 start-up data (Bosch Sensortec)" src/bmi270/LICENSE
    part "M5GFX: the start-up of the display" $own/M5GFX.txt
    part "Jost: the digits of the picture \"Anime\" are drawn from this typeface" $own/Jost.txt
    part "ESP-IDF ${idf##*/} (Espressif Systems)" "$idf/LICENSE"
    part "ESP-IDF: the software of others in it" "$idf/docs/en/COPYRIGHT.rst"
    part "mDNS component (Espressif Systems)" "$mdns"
    c=$idf/components
    part "Newlib" "$c/newlib/COPYING.NEWLIB"
    part "FreeRTOS" "$c/freertos/FreeRTOS-Kernel/LICENSE.md"
    part "lwIP" "$c/lwip/lwip/COPYING"
    part "wpa_supplicant" "$c/wpa_supplicant/COPYING"
    part "FreeBSD net80211 (in the Wi-Fi libraries)" $own/net80211.txt
    part "Mbed TLS" "$c/mbedtls/mbedtls/LICENSE"
    part "Apache NimBLE" "$c/bt/host/nimble/nimble/LICENSE"
    part "HTTP parser" <(sed '/\*\//q' "$c/http_parser/http_parser.c")
    part "TLSF" $own/TLSF.txt
    part "The Rust standard library" $own/rust.txt
    # The crates inside it. cargo-about does not see them
    for name in addr2line gimli object miniz_oxide adler2 hashbrown foldhash memchr cfg-if rustc-demangle; do
        version=$(grep -A1 "^name = \"$name\"" "$std" | sed -n 's/^version = "\(.*\)"/\1/p' | sed q)
        [ -n "$version" ] || continue
        text=$(ls ~/.cargo/registry/src/*/"$name-$version"/{LICENSE-MIT,LICENSE-MIT.md,LICENSE} 2> /dev/null | sed q || true)
        [ -n "$text" ] || { echo "no license found for $name $version" >&2; return 1; }
        part "$name $version (in the Rust standard library)" "$text"
    done
    cat "$rust"
}
# Only a complete file takes the place of the old one
new=$(mktemp)
all > "$new"
tr -d '\r' < "$new" > ../THIRD-PARTY-LICENSES.txt
rm -f "$new"
