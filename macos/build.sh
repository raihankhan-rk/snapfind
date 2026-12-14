#!/usr/bin/env bash
# Builds dist/SnapFind.app: the Finder extension, the search panel and the
# snapfind CLI, as one universal (Apple silicon + Intel) app bundle.
#
# Needs only Apple's Command Line Tools and Rust; Xcode is not required.
#
# Signing:
#   default                        ad-hoc signature: runs on this Mac only
#   SIGN_IDENTITY="Developer ID Application: Name (TEAMID)"
#                                  distributable; notarize afterwards (see docs/RELEASING.md)
#
# Options (environment variables):
#   ARCHS="arm64 x86_64"           architectures to build (default: both)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

archs="${ARCHS:-arm64 x86_64}"
identity="${SIGN_IDENTITY:--}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
min_macos="11.0"
sdk="$(xcrun --sdk macosx --show-sdk-path)"

app="dist/SnapFind.app"
build="target/macos-build"
rm -rf "$app" "$build"
mkdir -p "$build" "$app/Contents/MacOS" "$app/Contents/Helpers" \
  "$app/Contents/PlugIns/SnapFindFinder.appex/Contents/MacOS"

rust_target() {
  case "$1" in
    arm64) echo aarch64-apple-darwin ;;
    x86_64) echo x86_64-apple-darwin ;;
    *) echo "unknown arch: $1" >&2; exit 1 ;;
  esac
}

cli_parts=() app_parts=() ext_parts=()
for arch in $archs; do
  echo "==> Building for $arch"
  target="$(rust_target "$arch")"
  cargo build --release --locked --target "$target" --quiet
  cli_parts+=("target/$target/release/snapfind")

  swift_flags=(-O -swift-version 5 -sdk "$sdk" -target "$arch-apple-macos$min_macos")

  xcrun swiftc "${swift_flags[@]}" -module-name SnapFind \
    macos/App/*.swift -o "$build/SnapFind-$arch"
  app_parts+=("$build/SnapFind-$arch")

  # App extensions start in NSExtensionMain, not main().
  xcrun swiftc "${swift_flags[@]}" -module-name SnapFindFinder -parse-as-library \
    -application-extension -framework FinderSync \
    -Xlinker -e -Xlinker _NSExtensionMain \
    macos/Extension/*.swift -o "$build/SnapFindFinder-$arch"
  ext_parts+=("$build/SnapFindFinder-$arch")
done

echo "==> Assembling $app"
lipo -create "${cli_parts[@]}" -output "$app/Contents/Helpers/snapfind"
lipo -create "${app_parts[@]}" -output "$app/Contents/MacOS/SnapFind"
lipo -create "${ext_parts[@]}" -output "$app/Contents/PlugIns/SnapFindFinder.appex/Contents/MacOS/SnapFindFinder"

sed "s/__VERSION__/$version/g" macos/App/Info.plist > "$app/Contents/Info.plist"
sed "s/__VERSION__/$version/g" macos/Extension/Info.plist \
  > "$app/Contents/PlugIns/SnapFindFinder.appex/Contents/Info.plist"
cp LICENSE-MIT LICENSE-APACHE "$app/Contents/Resources/" 2>/dev/null || {
  mkdir -p "$app/Contents/Resources"
  cp LICENSE-MIT LICENSE-APACHE "$app/Contents/Resources/"
}
plutil -lint -s "$app/Contents/Info.plist" "$app/Contents/PlugIns/SnapFindFinder.appex/Contents/Info.plist"

echo "==> Signing (${identity/#-/ad-hoc})"
sign=(codesign --force --options runtime --sign "$identity")
if [ "$identity" != "-" ]; then
  sign+=(--timestamp)
fi
# Inside out: helper, extension (sandboxed), then the app.
"${sign[@]}" "$app/Contents/Helpers/snapfind"
"${sign[@]}" --entitlements macos/Extension/Extension.entitlements \
  "$app/Contents/PlugIns/SnapFindFinder.appex"
"${sign[@]}" --entitlements macos/App/App.entitlements "$app"
codesign --verify --strict --deep "$app"

echo "==> Built $app ($version, $archs)"
