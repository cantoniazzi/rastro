#!/usr/bin/env bash
# Tests for rastro-mac-helper that need no device. Usage: tests/run.sh
set -euo pipefail

cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

./build.sh "$work/rastro-mac-helper" 2>/dev/null
scripts/swiftc.sh -swift-version 5 tests/MakeFixture.swift -o "$work/make-fixture"
"$work/make-fixture" "$work/fixture.jpg"

failures=0
check() {
  local name="$1" json="$2" expression="$3"
  if python3 -I -c "import json,sys; d=json.loads(sys.argv[1]); sys.exit(0 if ($expression) else 1)" "$json"; then
    echo "ok   $name"
  else
    echo "FAIL $name: $json"
    failures=$((failures + 1))
  fi
}

source_meta="$("$work/rastro-mac-helper" inspect --in "$work/fixture.jpg")"
check "fixture carries GPS (sanity)" "$source_meta" 'd["has_gps"] and d["meta"]["lat"] > 48'

"$work/rastro-mac-helper" decode --in "$work/fixture.jpg" --out "$work/derivative.jpg" --max 600 >/dev/null
derived="$("$work/rastro-mac-helper" inspect --in "$work/derivative.jpg")"
check "decode drops GPS" "$derived" 'not d["has_gps"] and "lat" not in d["meta"]'
check "decode drops capture date and camera" "$derived" \
  'not any(k in d["meta"] for k in ("exif_datetime_original", "exif_offset", "make", "model"))'
check "decode applies orientation (landscape pixels, orientation 6 -> portrait)" "$derived" \
  'd["width"] == 400 and d["height"] == 600 and d["meta"].get("orientation", 1) == 1'

"$work/rastro-mac-helper" render --in "$work/fixture.jpg" --out "$work/post.jpg" --size 1080x1350 >/dev/null
post="$("$work/rastro-mac-helper" inspect --in "$work/post.jpg")"
check "render makes an exact 1080x1350 post" "$post" 'd["width"] == 1080 and d["height"] == 1350'
check "render drops GPS, capture date and camera" "$post" \
  'not d["has_gps"] and not any(k in d["meta"] for k in ("lat", "exif_datetime_original", "make"))'

edited="$("$work/rastro-mac-helper" render --in "$work/fixture.jpg" --out "$work/edited.jpg" --size 540x675 \
  --crop 0.1,0.2,0.8,0.6667 --matrix 1.2,0,0,-0.05,0,1.1,0,0,0,0,0.9,0.02)"
check "render applies a crop and a color matrix" "$edited" 'd["width"] == 540 and d["height"] == 675'

if "$work/rastro-mac-helper" render --in "$work/fixture.jpg" --out "$work/bad.jpg" --size 1080x1350 \
  --crop 2,2,1,1 >/dev/null 2>&1; then
  echo "FAIL render rejects a crop outside the image"
  failures=$((failures + 1))
else
  echo "ok   render rejects a crop outside the image"
fi

exit "$failures"
