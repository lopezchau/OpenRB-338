#!/bin/bash
# Checks the installed component: auval, tests/smoke.mm, and the same test in an app sandbox.
cd "$(dirname "$0")/.."; mkdir -p build; r=0
for s in Or38 Orb2 Orb8 Orb9; do
  auval -v aumu $s Orbs > build/auval-$s.log 2>&1 && echo "auval $s: OK" || { echo "auval $s: FAILED"; r=1; }
done
cat > build/smoke.plist <<P
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>local.openrb338.smoke</string><key>CFBundleName</key><string>smoke</string></dict></plist>
P
cat > build/sandbox.plist <<P
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>com.apple.security.app-sandbox</key><true/><key>com.apple.security.cs.disable-library-validation</key><true/></dict></plist>
P
clang++ -std=c++20 -fobjc-arc -arch arm64 -Wno-deprecated-declarations tests/smoke.mm -o build/smoke \
  -framework AudioToolbox -framework AppKit -framework CoreAudio \
  -Wl,-sectcreate,__TEXT,__info_plist,build/smoke.plist || exit 1
cp build/smoke build/smoke-sandbox
codesign -f -s - --entitlements build/sandbox.plist build/smoke-sandbox 2>/dev/null
for t in smoke smoke-sandbox; do
  perl -e 'alarm 40; exec @ARGV' ./build/$t > build/$t.log 2>&1 || r=1
  echo "$t: $(tail -1 build/$t.log)"
done
exit $r
