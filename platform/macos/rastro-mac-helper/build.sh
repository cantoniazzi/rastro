#!/usr/bin/env bash
# Builds rastro-mac-helper. Usage: ./build.sh [output path]
set -euo pipefail

cd "$(dirname "$0")"
out="${1:-.build/rastro-mac-helper}"
mkdir -p "$(dirname "$out")"

scripts/swiftc.sh -O -swift-version 5 -target "$(uname -m)-apple-macos14.0" \
  -framework ImageCaptureCore -framework ImageIO -framework CoreGraphics -framework CoreImage \
  Sources/rastro-mac-helper/*.swift -o "$out"
echo "built $out" >&2
