#!/usr/bin/env bash
# Downloads the GeoNames reference data RASTRO uses to name places offline.
# GeoNames data is licensed under CC BY 4.0 (https://www.geonames.org).
#
# Usage: scripts/fetch-geonames.sh [destination]   (default: data/geonames)
set -euo pipefail

dest="${1:-$(cd "$(dirname "$0")/.." && pwd)/data/geonames}"
base="https://download.geonames.org/export/dump"
mkdir -p "$dest"

curl -fsSL --retry 3 "$base/cities1000.zip" -o "$dest/cities1000.zip"
unzip -o -q "$dest/cities1000.zip" cities1000.txt -d "$dest"
rm "$dest/cities1000.zip"
curl -fsSL --retry 3 "$base/countryInfo.txt" -o "$dest/countryInfo.txt"

echo "GeoNames data in $dest: $(wc -l < "$dest/cities1000.txt" | tr -d ' ') places" >&2
