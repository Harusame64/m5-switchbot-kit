#!/bin/bash
# Makes THIRD-PARTY-LICENSES.txt: the licenses of everything that ends up in the firmware. Run it after a change of dependencies.
# Needs cargo-about and a built firmware (ESP-IDF and its components are taken from there). Runs where build.sh does;
# with a list made by cargo-about elsewhere:  tools/licenses.sh rust.txt
#   (cd firmware && RUSTUP_TOOLCHAIN=stable cargo about generate about.hbs -o rust.txt)
set -e
cd "$(dirname "$0")/../firmware"
idf=$(ls -d ~/.espressif/esp-idf/v* | tail -1)
rust=$1
if [ -z "$rust" ]; then
    rust=$(mktemp)
    RUSTUP_TOOLCHAIN=stable cargo about generate about.hbs -o "$rust"
fi
mdns=$(find ~/sbl-target* -path '*managed_components/espressif__mdns/LICENSE' | head -1)
part() {
    printf '%80s\n' '' | tr ' ' =
    printf '%s\n\n' "$1"
    cat "$2"
    echo
}
{
    echo "switchbot-local contains the following software of others. Its own license is in LICENSE."
    echo
    echo "The digits of the picture \"Anime\" are drawn from the typeface Jost (SIL Open Font License 1.1,"
    echo "https://github.com/indestructible-type/Jost)."
    echo
    part "BMI270 start-up data (Bosch Sensortec)" src/bmi270/LICENSE
    part "ESP-IDF ${idf##*/} (Espressif Systems)" "$idf/LICENSE"
    part "ESP-IDF: the software of others in it" "$idf/docs/en/COPYRIGHT.rst"
    part "mDNS component (Espressif Systems)" "$mdns"
    c=$idf/components
    part "Newlib" $c/newlib/COPYING.NEWLIB
    part "FreeRTOS" $c/freertos/FreeRTOS-Kernel/LICENSE.md
    part "lwIP" $c/lwip/lwip/COPYING
    part "wpa_supplicant" $c/wpa_supplicant/COPYING
    part "Mbed TLS" $c/mbedtls/mbedtls/LICENSE
    part "Apache NimBLE" $c/bt/host/nimble/nimble/LICENSE
    part "HTTP parser" <(sed '/\*\//q' $c/http_parser/http_parser.c)
    part "TLSF" <(sed '/\*\//q' $c/heap/tlsf/tlsf.c)
    cat "$rust"
} | tr -d '\r' > ../THIRD-PARTY-LICENSES.txt
