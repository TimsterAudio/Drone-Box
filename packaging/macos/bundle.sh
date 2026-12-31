#!/bin/bash
# Build "Drone Box.app" and the disk image, on a Mac (CI runs it on GitHub's macOS runners).
#
#   packaging/macos/bundle.sh VERSION OUT_NAME
#
# Builds Drone Box for Apple silicon and Intel, joins them into one universal program, wraps it in
# "Drone Box.app" (Info.plist, the icon), signs it ad hoc (no Apple developer certificate: the
# first open needs Privacy & Security › Open Anyway), and makes OUT_NAME.dmg holding the app, a
# link to Applications, the user guide, the README and the changelog. Leaves "Drone Box.app" in
# dist/ too.
set -euo pipefail
ver=$1
out=$2
here=$(cd "$(dirname "$0")" && pwd)
export MACOSX_DEPLOYMENT_TARGET=11.0

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$t"
  cargo build --release --target "$t"
done

rm -rf dist && mkdir -p dist
app="dist/Drone Box.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/drone-box" \
  target/aarch64-apple-darwin/release/drone-box target/x86_64-apple-darwin/release/drone-box
sed "s/@VERSION@/$ver/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# The icon: every size macOS asks for, from the 1024-pixel PNG.
set_dir=$(mktemp -d)/DroneBox.iconset
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z $s $s "$here/icon.png" --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$here/icon.png" --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/DroneBox.icns"

codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
lipo -info "$app/Contents/MacOS/drone-box"

# The disk image: drag the app to Applications.
stage=$(mktemp -d)/stage
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
cp README.md CHANGELOG.md "Drone Box User Guide.html" "$stage/"
hdiutil create -volname "Drone Box $ver" -srcfolder "$stage" -ov -format UDZO "$out.dmg"
