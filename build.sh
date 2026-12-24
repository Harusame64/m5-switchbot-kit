#!/bin/bash
# Build inside WSL (on Windows, Rust for the ESP32 needs MSVC)
#   From Windows:  wsl bash ./build.sh [clippy etc.]
#                  wsl bash ./build.sh example fan   (firmware/examples/fan.rs)
# Output stays on the WSL side (/mnt is slow). Only the ELFs to flash are copied to firmware/target/
set -e
# Not there if Rust came from Homebrew or another package manager
if [ -f ~/.cargo/env ]; then . ~/.cargo/env; else export PATH="$HOME/.cargo/bin:$PATH"; fi
[ -f ~/export-esp.sh ] || {
    echo "The Rust compiler for the ESP32 is missing (no ~/export-esp.sh). Install it once (on Windows: inside WSL):"
    echo "  cargo install espup ldproxy"
    echo "  espup install --targets esp32,esp32s3"
    echo "Then build again. What else is needed: docs/customizing.md, Build and flash"
    exit 1
}
. ~/export-esp.sh
export CARGO_TARGET_DIR=~/sbl-target
# SBL_BOARD=s3r: for the ATOMS3R (ESP32-S3) in place of the ATOM Matrix. In a folder of its own; the ELF names get -s3r
# SBL_BOARD=devkit: for other boards with an ESP32: only the BOOT button, no LEDs (-devkit)
# SBL_PSRAM=1 with s3r: with the 8 MB outside the chip (-s3r-psram)
chip=esp32 board= defaults=sdkconfig.defaults
case "$SBL_BOARD:$SBL_PSRAM" in
    :) ;;
    devkit:) board=-devkit ;;
    s3r:|s3r:1)
        chip=esp32s3 board=-s3r CARGO_TARGET_DIR=~/sbl-target-s3r
        defaults="sdkconfig.defaults;sdkconfig.s3r"
        [ -z "$SBL_PSRAM" ] || { board=-s3r-psram; defaults="$defaults;sdkconfig.psram"; } ;;
    *) echo "unknown SBL_BOARD=$SBL_BOARD SBL_PSRAM=$SBL_PSRAM"; exit 1 ;;
esac
# To give away: in a folder of its own, because its compiler flags would build everything anew each time
if [ "$SBL_ENV" = release.env ]; then
    CARGO_TARGET_DIR=$CARGO_TARGET_DIR-release defaults="$defaults;sdkconfig.release"
fi
sbl_board=$SBL_BOARD
# Always, so that what the caller's shell may hold does not get in
export MCU=$chip CARGO_BUILD_TARGET=xtensa-$chip-espidf ESP_IDF_SDKCONFIG_DEFAULTS=$defaults
cd "$(dirname "$0")/firmware"
# Settings come from local.env. For another device: SBL_ENV=other.env ./build.sh (the ELF name gets -other)
env_name=${SBL_ENV:-local.env}
# Do not let SBL_* from the outer shell in (what belongs to one device must not end up in the build of another)
unset $(compgen -v SBL_)
env_file=../$env_name
[ -f "$env_file" ] || { echo "$env_file  not found"; exit 1; }
# Without the CR of a file saved on Windows: "any" with one would permit nothing
eval "$(tr -d '\r' < "$env_file")"
# If you have one of each board: each may operate plugs only with the program made for it
case "$board" in -s3r*) SBL_DEVICE_MAC=${SBL_DEVICE_MAC_S3R:-$SBL_DEVICE_MAC} ;; esac
[ -z "$sbl_board" ] || export SBL_BOARD=$sbl_board
# ELF name suffix. Taken from the settings file name, not its contents, so a build never gets the name of another
case "$env_name" in
    local.env) suffix= ;;
    *) name=${env_name%.env}; suffix=-${name#*/} ;;
esac
# Bots that may be pressed: SBL_BOTS, in the same form as SBL_PLUGS
# Plugs that may be operated (MACs without separators, comma separated, or any). If unset, none can be operated
export SBL_PLUGS ${SBL_BOTS:+SBL_BOTS} ${SBL_BORROW_ARDUINO:+SBL_BORROW_ARDUINO} ${SBL_HOST:+SBL_HOST} ${SBL_DEVICE_MAC:+SBL_DEVICE_MAC}
echo "Settings: $env_name (ELF: *$board$suffix.elf / device: ${SBL_DEVICE_MAC:-any})"
# Heater: endpoint, token, meter, plug, certificate (root.pem of the fake AWS; the real AWS if unset)
for v in SBL_HEATER_URL SBL_HEATER_TOKEN SBL_HEATER_METER SBL_HEATER_PLUG SBL_HEATER_CA \
         SBL_HEATER_DDNS SBL_HEATER_DDNS_TOKEN SBL_HEATER_DDNS_URL; do
    if [ -n "${!v}" ]; then export "$v"; fi
done
# Cargo does not notice a change of sdkconfig.defaults and would go on with the old settings without a word
sum=$(cat ${defaults//;/ } | tr -d '\r' | { sha256sum 2>/dev/null || shasum -a 256; })
stamp=$CARGO_TARGET_DIR/sdkconfig.sum
if [ "$(cat "$stamp" 2>/dev/null)" != "$sum" ]; then
    echo "sdkconfig.defaults has changed: building ESP-IDF anew (a few minutes)"
    cargo clean --release -p esp-idf-sys
    rm -f "$stamp"
fi
# To give away: nothing about the computer it was built on
flags=()
if [ "$env_name" = release.env ]; then
    src=$(cd .. && pwd)
    # The last one that fits counts, and the repository may be inside the home folder
    flags=(--config "target.xtensa-$chip-espidf.rustflags=['--remap-path-prefix=$HOME=', '--remap-path-prefix=$src=']")
fi
# Work trees share the build folder. After a build in another one, Cargo may take that one's pages for ours: always make them
touch build.rs
if [ "$1" = example ]; then
    cargo build --release "${flags[@]}" --example "$2"
    echo "$sum" > "$stamp"
    mkdir -p target
    cp "$CARGO_TARGET_DIR/xtensa-$chip-espidf/release/examples/$2" "target/example-$2$board$suffix.elf"
    exit
fi
cargo "${@:-build}" --release "${flags[@]}"
mkdir -p "$CARGO_TARGET_DIR" && echo "$sum" > "$stamp"
# Copy the ELFs to flash (sbl-firmware for the KIT, sbl-heater for the heater)
if [ -z "$1" ]; then
    mkdir -p target
    for bin in sbl-firmware sbl-heater; do
        elf=$CARGO_TARGET_DIR/xtensa-$chip-espidf/release/$bin
        [ -f "$elf" ] && cp "$elf" "target/$bin$board$suffix.elf"
    done
fi
