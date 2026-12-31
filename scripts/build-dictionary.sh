#!/bin/sh
# Build the dictionary files that the packages install next to each other
# (Linux: /usr/share/easime/dictionary/). The output is always in
# target/dictionary/ (the paths the package metadata points at):
#   mozc.bin                       Japanese
#   chinese-simplified.pinyin      Chinese
#   chinese-traditional.pinyin
#
# Usage:
#   scripts/build-dictionary.sh all      # everything a package needs (used by
#                                        # the CI and the release workflow)
#   scripts/build-dictionary.sh mozc [SRC_DIR]
#                                        # Japanese: fetches the pinned Mozc
#                                        # files (checksum verified) into
#                                        # SRC_DIR (default target/mozc-src)
#                                        # and converts them
#   scripts/build-dictionary.sh chinese [SRC_DIR]
#                                        # Chinese: the same with the word list
#                                        # and OpenCC (default
#                                        # target/chinese-src)
#   scripts/build-dictionary.sh sample   # tiny Japanese dictionary from the
#                                        # committed fixture; no download
#                                        # (quick local tries only: it cannot
#                                        # convert real words, so never
#                                        # package it)
#
# Run from the repository root.

set -eu

mode=${1:-}
dir=target/dictionary
commit=$(sed -n 's/^MOZC_COMMIT=//p' scripts/fetch-mozc-dictionary.sh)

tool() {
    cargo run --release --locked -p easime-dict-tool -- "$@"
}

mozc() {
    sh scripts/fetch-mozc-dictionary.sh "$1"
    tool build --out "$dir/mozc.bin" --mozc-commit "$commit" "$1"
}

chinese() {
    sh scripts/fetch-chinese-dictionary.sh "$1"
    tool chinese --words "$1/rawdict_utf16_65105_freq.txt" --opencc "$1" --out-dir "$dir"
}

mkdir -p "$dir"
case "$mode" in
    all)
        mozc target/mozc-src
        chinese target/chinese-src
        ;;
    mozc) mozc "${2:-target/mozc-src}" ;;
    chinese) chinese "${2:-target/chinese-src}" ;;
    sample)
        tool build --out "$dir/mozc.bin" --mozc-commit "$commit" \
            crates/easime-dict-tool/tests/fixtures/mozc-sample.txt
        ;;
    *)
        echo "usage: $0 all|mozc [SRC_DIR]|chinese [SRC_DIR]|sample" >&2
        exit 2
        ;;
esac
