# Sourced by the fetch-*-dictionary.sh scripts, not run by itself.
#
# fetch_verified DEST BASE FILES
#   Download FILES (lines of "path-under-BASE  sha256") into DEST. Files in
#   DEST that already match are not downloaded again. On any mismatch the bad
#   download is deleted, an error is printed and the script ends without
#   touching files that were already verified.

fail() {
    echo "$(basename "$0"): $*" >&2
    exit 1
}

if command -v sha256sum >/dev/null 2>&1; then
    sha256_of() { sha256sum "$1" | cut -d' ' -f1; }
elif command -v shasum >/dev/null 2>&1; then
    sha256_of() { shasum -a 256 "$1" | cut -d' ' -f1; }
else
    fail "need sha256sum or shasum"
fi
command -v curl >/dev/null 2>&1 || fail "need curl"

fetch_verified() {
    dest=$1
    base=$2
    files=$3
    mkdir -p "$dest"
    tmp=$(mktemp -d "$dest/.fetch.XXXXXX") || fail "cannot create a temp dir in $dest"
    trap 'rm -rf "$tmp"' EXIT INT TERM

    # Phase 1: download and verify everything into the temp dir.
    while read -r path sum; do
        [ -n "$path" ] || continue
        name=$(basename "$path")
        if [ -f "$dest/$name" ] && [ "$(sha256_of "$dest/$name")" = "$sum" ]; then
            echo "ok (already present) $name"
            continue
        fi
        echo "downloading $name"
        case "$base" in
            https://*) curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$tmp/$name" "$base/$path" ;;
            *) curl -fsSL --retry 3 -o "$tmp/$name" "$base/$path" ;;
        esac || fail "download failed: $base/$path"
        actual=$(sha256_of "$tmp/$name")
        if [ "$actual" != "$sum" ]; then
            rm -f "$tmp/$name"
            fail "checksum mismatch for $name: expected $sum, got $actual; refusing to use it"
        fi
        echo "ok (verified) $name"
    done <<LIST
$files
LIST

    # Phase 2: move the verified downloads into place.
    for file in "$tmp"/*; do
        [ -f "$file" ] || continue
        mv -f "$file" "$dest/$(basename "$file")"
    done
    rm -rf "$tmp"
}
