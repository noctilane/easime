#!/bin/sh
# Download what the pinyin dictionaries are made from, at pinned commits: the
# word list of the pinyin input method of the Android Open Source Project
# (from a GitHub mirror of it) and the simplified to traditional tables of
# OpenCC.
#
# Usage: scripts/fetch-chinese-dictionary.sh DEST_DIR
#
# Every file is checked against a SHA-256 checksum recorded below; see
# scripts/fetch-verified.sh.
#
# Build the dictionaries from the result with:
#   cargo run --release -p easime-dict-tool -- chinese \
#       --words DEST_DIR/rawdict_utf16_65105_freq.txt --opencc DEST_DIR --out-dir DIR
#
# When you change a pinned commit, update the checksums, THIRD_PARTY_LICENSES.md
# and the license files in data/aosp-pinyin and data/opencc together.

set -eu

PINYIN_COMMIT=1702573e564ed55257d7473b4e75edd19d53ad12
OPENCC_COMMIT=025f371dc76b598d77384fbdab90c937471844d8
PINYIN_BASE="https://raw.githubusercontent.com/LineageOS/android_packages_inputmethods_PinyinIME/$PINYIN_COMMIT"
OPENCC_BASE="https://raw.githubusercontent.com/BYVoid/OpenCC/$OPENCC_COMMIT"

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    echo "usage: $0 DEST_DIR" >&2
    exit 2
fi
. "$(dirname "$0")/fetch-verified.sh"

# "path-in-repo  sha256" pairs, one per line.
fetch_verified "$1" "$PINYIN_BASE" '
jni/data/rawdict_utf16_65105_freq.txt 408700f28a56091fa07f3b849a0f134fbfc71e6b2ae9b3f52973a5b076f599ff
NOTICE b5830d96fb5a7e7e7ebcc295f352846b4b998e78fdc8f9aa68e134d2e4b39986
'
fetch_verified "$1" "$OPENCC_BASE" '
data/dictionary/STCharacters.txt a0ca1601c70648cf48b33c3c6210ccbecc5c7eead4b4c3daf76587ba2c03582b
data/dictionary/STPhrases.txt f6eab5e5c6dd7640597878d3dfc6599ee1279d2bc91561eadd8e114194e2925a
data/dictionary/TWVariants.txt e187278e119c427ca561180ac5da5b20e9f8681190458f35c327ce499e95a6a5
LICENSE b534e465949558eec2597b04f5092b5e161236a68dfbfd04d547592ac3964308
'

echo "the sources of the pinyin dictionaries are in $1"
