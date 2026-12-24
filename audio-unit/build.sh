#!/bin/bash
# Builds build/OpenRB-338.component with Apple's Command Line Tools (no Xcode, no Rust).
#   ./build.sh          build
#   ./build.sh install  build and copy to ~/Library/Audio/Plug-Ins/Components
#   ./build.sh package  build and make the zip of a release
set -euo pipefail
cd "$(dirname "$0")"
VERSION=2026.1204.1105 # of the official release whose VST3 is wrapped
SHA256=5d34d4abd8787a76e0b1e8ca1f64248720fbaf1c93135179671df26881f3287d
C=build/OpenRB-338.component; A=third_party/AudioUnitSDK
mkdir -p build/obj; rm -rf build/OpenRB-338.component
mkdir -p "$C/Contents/MacOS" "$C/Contents/PlugIns" "$C/Contents/Resources"

if [[ ! -d third_party/OpenRB-338.vst3 ]]; then
  N=OpenRB-338-$VERSION-aarch64-apple-darwin
  curl -fL -o build/vst3.tar.gz "https://github.com/pingw33n/OpenRB-338/releases/download/v$VERSION/$N.tar.gz"
  echo "$SHA256  build/vst3.tar.gz" | shasum -a 256 -c -
  tar xzf build/vst3.tar.gz -C third_party --strip-components 2 "$N/plugins/OpenRB-338.vst3"
fi

F=(-arch arm64 -mmacosx-version-min=12.0 -O2 -DRELEASE=1 -DNDEBUG -fvisibility=hidden
  -Ithird_party -I$A/include -Wno-deprecated-declarations)
objs=()
for s in $A/src/AudioUnitSDK/*.cpp third_party/pluginterfaces/base/{funknown,coreiids}.cpp \
  src/vst3host.cpp src/audiounit.mm; do
  o=build/obj/$(basename "$s").o; x=(); [[ $s == *.mm ]] && x=(-fobjc-arc)
  clang++ -std=c++23 "${F[@]}" ${x[@]+"${x[@]}"} -c "$s" -o "$o"; objs+=("$o")
done
clang++ -arch arm64 -mmacosx-version-min=12.0 -bundle "${objs[@]}" -o "$C/Contents/MacOS/OpenRB-338" \
  -framework AudioToolbox -framework CoreAudio -framework CoreMIDI -framework CoreFoundation -framework AppKit
cp ../LICENSE THIRD-PARTY-LICENSES.txt "$C/Contents/Resources/"
cp -R third_party/OpenRB-338.vst3 "$C/Contents/PlugIns/"
cp Info.plist "$C/Contents/Info.plist"
xattr -cr "$C"
codesign --force --sign - "$C/Contents/PlugIns/OpenRB-338.vst3"
codesign --force --sign - "$C"
codesign --verify --deep --strict "$C"
echo "Built $C"

case ${1:-} in
install)
  D=${HOME:?}/Library/Audio/Plug-Ins/Components; mkdir -p "$D"
  rm -rf "${HOME:?}/Library/Audio/Plug-Ins/Components/OpenRB-338.component"
  cp -R "$C" "$D/"; killall -9 AudioComponentRegistrar 2>/dev/null || true
  echo "Installed in $D" ;;
package)
  Z=$PWD/build/OpenRB-338-AU-$VERSION-arm64.zip
  T=$(mktemp -d); O="$T/OpenRB-338 Audio Unit"; mkdir "$O" # a fresh folder each time
  cp -R "$C" "$O/"; cp ../LICENSE THIRD-PARTY-LICENSES.txt README.md "$O/"
  xattr -cr "$O"; ditto -c -k --norsrc --keepParent "$O" "$Z"
  shasum -a 256 "$Z" ;;
esac
