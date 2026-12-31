#!/usr/bin/env bash
# swiftc wrapper that works around a broken Command Line Tools install.
#
# Some Command Line Tools upgrades leave a stale usr/include/swift/module.modulemap next to
# bridging.modulemap. Both define SwiftBridging, so every Swift build fails with "redefinition
# of module 'SwiftBridging'". When that is detected, hide the stale file through a VFS overlay
# instead of asking for sudo. The permanent fix is to move that one file out of the toolchain.
set -euo pipefail

swift_include="$(xcode-select -p)/usr/include/swift"
flags=()
if [[ -f "$swift_include/module.modulemap" && -f "$swift_include/bridging.modulemap" ]]; then
  work="${TMPDIR:-/tmp}/rastro-swiftc-overlay"
  mkdir -p "$work"
  : > "$work/empty.modulemap"
  cat > "$work/vfs-overlay.yaml" <<YAML
{ "version": 0, "case-sensitive": "false", "roots": [ { "type": "directory",
  "name": "$swift_include", "contents": [ { "type": "file", "name": "module.modulemap",
  "external-contents": "$work/empty.modulemap" } ] } ] }
YAML
  flags+=(-vfsoverlay "$work/vfs-overlay.yaml" -Xcc -ivfsoverlay -Xcc "$work/vfs-overlay.yaml")
fi

exec swiftc ${flags[@]+"${flags[@]}"} "$@"
