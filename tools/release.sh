#!/bin/bash
# Makes the files to give away from the ELFs of release.env, two per device, in dist/. Build them first, where build.sh runs:
#   SBL_ENV=release.env ./build.sh ;  the same with SBL_BOARD=s3r and SBL_BOARD=devkit
# Then this, where espflash is (on Windows: Git Bash). The file goes to address 0 of an empty device.
# The one called -update is only the program. It goes to address 0x10000 of a device that has the kit, and keeps the settings.
# Stops if a file holds anything private: folder names of this computer, or a value of an .env file
set -e
cd "$(dirname "$0")/../firmware"
dist=../dist
mkdir -p $dist
rm -f $dist/m5-switchbot-kit-*.bin $dist/SHA256SUMS
# They come to dist only after the check
out=$dist/unchecked
rm -rf $out
mkdir $out
trap 'rm -rf "$out"' EXIT
one() { # name, chip, flash size, ELF, partitions
    # A build that failed leaves the ELF of an earlier one behind
    [ -f "target/$4" ] || { echo "$4 not found: build it first"; exit 1; }
    while IFS= read -r file; do
        [ "$file" != build.rs ] || continue # build.sh touches it each time
        if [ "$file" -nt "target/$4" ]; then echo "$4 is older than $file: build it again"; exit 1; fi
    done < <(git ls-files -- . ../core ../kit_core ../heater_core ../screen ../build.sh ../release.env)
    espflash save-image --merge --skip-padding --chip "$2" --flash-size "$3" --partition-table "$5" "target/$4" "$out/m5-switchbot-kit-$1.bin" > /dev/null
    # From app0 on, which begins at the same place in all of them. There are no updates over Wi-Fi, so app1 is never the one that runs
    tail -c +$((0x10000 + 1)) "$out/m5-switchbot-kit-$1.bin" > "$out/m5-switchbot-kit-$1-update.bin"
}
one atom-matrix esp32 4mb sbl-firmware-release.elf partitions.csv
one atoms3r esp32s3 8mb sbl-firmware-s3r-release.elf partitions-s3r.csv
one esp32-devkit esp32 4mb sbl-firmware-devkit-release.elf partitions.csv
bad=0
check() { # what, pattern (fixed text)
    if grep -aqF -- "$2" $out/m5-switchbot-kit-*.bin; then echo "PRIVATE: $1"; bad=1; fi
}
check "a home folder" /home/
check "a home folder" /Users/
check "a Windows folder" /mnt/
check "the name of this user" "/$(basename "$HOME")/"
for f in ../*.env; do
    [ "$f" = ../release.env ] && continue
    [ -f "$f" ] || continue
    while IFS='=' read -r key value || [ -n "$key" ]; do
        value=${value#[\"\']}; value=${value%[\"\']}
        IFS=', ' read -ra values <<< "$value"
        for v in "${values[@]}"; do
            [ ${#v} -lt 8 ] || check "$key of $(basename "$f")" "$v"
        done
    done < <(tr -d '\r' < "$f" | sed -n 's/^\(export \)\{0,1\}\(SBL_[A-Z0-9_]*=\)/\2/p')
done
[ $bad = 0 ] || { echo "Nothing made"; exit 1; }
mv $out/*.bin $dist/
cp ../LICENSE ../THIRD-PARTY-LICENSES.txt $dist/
rmdir $out
trap - EXIT
cd $dist
{ sha256sum m5-switchbot-kit-*.bin 2> /dev/null || shasum -a 256 m5-switchbot-kit-*.bin; } > SHA256SUMS
ls -l
