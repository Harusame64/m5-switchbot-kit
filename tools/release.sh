#!/bin/bash
# Makes the files to give away from the ELFs of release.env, one per device, in dist/. Build them first, where build.sh runs:
#   SBL_ENV=release.env ./build.sh ;  the same with SBL_BOARD=s3r and SBL_BOARD=devkit
# Then this, where espflash is (on Windows: Git Bash). Each file goes to address 0 of an empty device.
# Stops if a file holds anything private: folder names of this computer, or a value of an .env file
set -e
cd "$(dirname "$0")/../firmware"
out=../dist
mkdir -p $out
rm -f $out/switchbot-local-*.bin $out/SHA256SUMS
one() { # name, chip, flash size, ELF
    espflash save-image --merge --skip-padding --chip "$2" --flash-size "$3" --partition-table partitions.csv "target/$4" "$out/switchbot-local-$1.bin" > /dev/null
}
one atom-matrix esp32 4mb sbl-firmware-release.elf
one atoms3r esp32s3 8mb sbl-firmware-s3r-release.elf
one esp32-devkit esp32 4mb sbl-firmware-devkit-release.elf
bad=0
check() { # what, pattern (fixed text)
    if grep -aqF -- "$2" $out/switchbot-local-*.bin; then echo "PRIVATE: $1"; bad=1; fi
}
check "a home folder" /home/
check "a home folder" /Users/
check "a Windows folder" /mnt/
for f in ../*.env; do
    [ "$f" = ../release.env ] && continue
    [ -f "$f" ] || continue
    while IFS='=' read -r key value; do
        value=${value#[\"\']}; value=${value%[\"\']}
        IFS=', ' read -ra values <<< "$value"
        for v in "${values[@]}"; do
            [ ${#v} -lt 8 ] || check "$key of $(basename "$f")" "$v"
        done
    done < <(tr -d '\r' < "$f" | sed -n 's/^\(export \)\{0,1\}\(SBL_[A-Z0-9_]*=\)/\2/p')
done
[ $bad = 0 ] || { rm -f $out/switchbot-local-*.bin; echo "Nothing made"; exit 1; }
cp ../LICENSE ../THIRD-PARTY-LICENSES.txt $out/
cd $out
{ sha256sum switchbot-local-*.bin 2> /dev/null || shasum -a 256 switchbot-local-*.bin; } > SHA256SUMS
ls -l
