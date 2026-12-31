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

exit "$failures"
