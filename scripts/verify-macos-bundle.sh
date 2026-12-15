#!/usr/bin/env bash
set -euo pipefail

bundle=${1:?Expected the Tauri bundle directory}
images=("$bundle"/dmg/*.dmg)
if [[ ${#images[@]} != 1 || ! -f "${images[0]}" ]]; then
  echo "Expected one DMG in $bundle/dmg" >&2
  exit 1
fi

verify_app() {
  local app=$1
  # A linker-signed executable can pass checks on its own without sealing Info.plist or resources.
  test -s "$app/Contents/_CodeSignature/CodeResources"
  codesign --verify --deep --strict --verbose=2 "$app"
  codesign --display --verbose=2 "$app"
  if [[ "${APPLE_SIGNING_IDENTITY:-}" != "-" ]]; then
    xcrun stapler validate "$app"
    spctl --assess --type execute --verbose=2 "$app"
  fi
}

verify_app "$bundle/macos/Cadris.app"
mount_point=$(mktemp -d)
trap 'hdiutil detach "$mount_point" >/dev/null 2>&1 || true; rmdir "$mount_point"' EXIT
hdiutil attach -readonly -nobrowse -mountpoint "$mount_point" "${images[0]}"
verify_app "$mount_point/Cadris.app"
