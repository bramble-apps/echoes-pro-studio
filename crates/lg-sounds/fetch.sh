#!/bin/sh
# Downloads Bramble Studio's sampled-instrument library and Bramble Loops (release assets), verifies them and installs.
#
#   crates/lg-sounds/fetch.sh [DEST]
#
# DEST defaults to ~/.local/share/bramble-studio/sounds (the app also looks in $BRAMBLE_SOUNDS,
# <exe dir>/sounds and /usr/share/bramble-studio/sounds). Override the release folder with
# BRAMBLE_SOUNDS_URL (a URL or local folder holding the manifest and parts) when testing.
#
# The archive is over GitHub's 2 GiB asset limit, so the release carries it in parts plus a manifest,
# echoes-sounds.sha256, one line per file: `<sha256>  <name>  <size in bytes>`. Lines named
# *.partN are the parts, in order; the one line without ".part" is the joined archive (its hash
# and size). Every part is checked (size, SHA-256) when it arrives, the parts are streamed into
# one archive (each part deleted once joined, so disk use stays near one archive), then the whole
# is checked again before it is unpacked.
set -eu

BASE="${BRAMBLE_SOUNDS_URL:-https://github.com/bramble-apps/echoes-pro-studio/releases/download/v0.1.1-alpha}"
MANIFEST=echoes-sounds.sha256

DEST="${1:-${XDG_DATA_HOME:-$HOME/.local/share}/bramble-studio/sounds}"
mkdir -p "$(dirname "$DEST")"
TMP="$(mktemp -d "$(dirname "$DEST")/.sounds-fetch.XXXXXX")"   # next to DEST (on disk, not /tmp)
trap 'rm -rf "$TMP"' EXIT INT TERM

get() { # name -> file
    case "$BASE" in
        http://*|https://*) curl -fL --retry 3 -C - --progress-bar -o "$2" "$BASE/$1" ;;
        *) cp "$BASE/$1" "$2" ;;
    esac
}

echo "Bramble sounds -> $DEST"
get "$MANIFEST" "$TMP/manifest"
PARTS="$(awk '$2 ~ /\.part[0-9]+$/ {print $2}' "$TMP/manifest")"
WHOLE="$(awk '$2 !~ /\.part[0-9]+$/ {print $2}' "$TMP/manifest")"
[ -n "$PARTS" ] && [ -n "$WHOLE" ] || { echo "bad manifest" >&2; exit 1; }
N="$(echo "$PARTS" | wc -l)"

check() { # name file: size and hash against the manifest
    want="$(awk -v n="$1" '$2 == n' "$TMP/manifest")"
    [ "$(stat -c%s "$2")" = "$(echo "$want" | awk '{print $3}')" ] || { echo "$1: wrong size" >&2; return 1; }
    [ "$(sha256sum "$2" | cut -d' ' -f1)" = "$(echo "$want" | awk '{print $1}')" ] || { echo "$1: checksum mismatch" >&2; return 1; }
}

i=0
: > "$TMP/sounds.tar"
for p in $PARTS; do
    i=$((i + 1))
    echo "part $i of $N: $p"
    get "$p" "$TMP/$p"
    check "$p" "$TMP/$p"
    cat "$TMP/$p" >> "$TMP/sounds.tar"
    rm -f "$TMP/$p"
done
check "$WHOLE" "$TMP/sounds.tar"

# the archive holds one top-level folder, bramble-sounds-<ver>/
mkdir -p "$TMP/x"
tar -xf "$TMP/sounds.tar" -C "$TMP/x" --no-same-owner --no-same-permissions
rm -f "$TMP/sounds.tar"
SRC="$(ls -d "$TMP"/x/bramble-sounds-* | head -1)"
[ -f "$SRC/VERSION" ] || { echo "unexpected archive layout" >&2; exit 1; }

rm -rf "$DEST.new"
mv "$SRC" "$DEST.new"
rm -rf "$DEST"
mv "$DEST.new" "$DEST"
echo "installed $(du -sh "$DEST" | cut -f1) in $DEST"
