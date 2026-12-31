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
    # From standard input: named, a path with a backslash (Windows) is escaped
    # in the output, and the checksum with it.
    sha256_of() { sha256sum < "$1" | cut -d' ' -f1; }
elif command -v shasum >/dev/null 2>&1; then
    sha256_of() { shasum -a 256 < "$1" | cut -d' ' -f1; }
else
    fail "need sha256sum or shasum"
fi
command -v curl >/dev/null 2>&1 || fail "need curl"

# A server that stops answering is given up on, not waited for.
download() {
    curl -fsSL --retry 3 --connect-timeout 30 --speed-limit 1000 --speed-time 60 "$@"
}

fetch_verified() {
    dest=$1
    base=$2
    files=$3
    mkdir -p "$dest"
    tmp=$(mktemp -d "$dest/.fetch.XXXXXX") || fail "cannot create a temp dir in $dest"
    trap 'rm -rf "$tmp"' EXIT
    # Interrupted, end (which cleans up), instead of going on without $tmp.
    trap 'exit 130' INT
    trap 'exit 143' TERM

    # Phase 1: download and verify everything into the temp dir.
    while read -r path sum; do
        [ -n "$path" ] || continue
        [ -n "$sum" ] || fail "no checksum recorded for $path"
        name=$(basename "$path")
        if [ -f "$dest/$name" ] && [ "$(sha256_of "$dest/$name")" = "$sum" ]; then
            echo "ok (already present) $name"
            continue
        fi
        echo "downloading $name"
        case "$base" in
            https://*) download --proto '=https' --tlsv1.2 -o "$tmp/$name" "$base/$path" ;;
            *) download -o "$tmp/$name" "$base/$path" ;;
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
