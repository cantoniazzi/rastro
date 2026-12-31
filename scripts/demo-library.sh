#!/usr/bin/env bash
# Builds a demo library from public-domain photos, to try RASTRO without a phone and to take
# README screenshots. The photos, made-up trips and credits are in scripts/demo/.
# Usage: scripts/demo-library.sh [LIBRARY_DIR]   (default: ~/Pictures/RASTRO-demo)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
library="${1:-$HOME/Pictures/RASTRO-demo}"
photos="$root/scripts/demo/photos.tsv"
cache="${XDG_CACHE_HOME:-$HOME/Library/Caches}/rastro-demo-photos"

if [[ "$(uname)" != Darwin ]]; then
  echo "This script uses sips, so it needs macOS." >&2
  exit 1
fi
if [[ ! -f "$root/data/geonames/cities1000.txt" ]]; then
  "$root/scripts/fetch-geonames.sh"
fi

mkdir -p "$library/originals/demo" "$library/thumbnails/demo" "$cache"
manifest="$(mktemp)"
trap 'rm -f "$manifest"' EXIT
printf 'file\tthumbnail\tlocal_time\tutc_offset\tlat\tlon\twidth\theight\n' >"$manifest"

count=0
while IFS=$'\t' read -r name _place local_time offset lat lon url _rest; do
  [[ -z "$name" || "$name" == name || "$name" == \#* ]] && continue
  cached="$cache/$(basename "$url")"
  if [[ ! -s "$cached" ]]; then
    echo "Downloading $name"
    curl -fsSL --retry 3 --retry-delay 5 -A "demo-library-fetcher/1.0" -o "$cached" "$url"
    sleep 1
  fi
  original="originals/demo/$name.jpg"
  thumbnail="thumbnails/demo/$name.jpg"
  cp "$cached" "$library/$original"
  sips -Z 512 "$library/$original" --out "$library/$thumbnail" >/dev/null
  width="$(sips -g pixelWidth "$library/$original" | awk '/pixelWidth/ { print $2 }')"
  height="$(sips -g pixelHeight "$library/$original" | awk '/pixelHeight/ { print $2 }')"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$original" "$thumbnail" "$local_time" "$offset" "$lat" "$lon" "$width" "$height" >>"$manifest"
  count=$((count + 1))
done <"$photos"

rastro() { cargo run --quiet --manifest-path "$root/Cargo.toml" -p rastro-cli -- --library "$library" "$@"; }
rastro import manifest "$manifest"
rastro discover --geodata "$root/data/geonames"

echo
echo "Demo library with $count photos ready at $library"
echo "Open it with: cd apps/desktop && RASTRO_LIBRARY=\"$library\" npm run tauri dev"
