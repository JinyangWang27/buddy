#!/usr/bin/env bash
# Fails unless macOS would open this app after a download with a browser: signed with a Developer ID, notarized by Apple,
# and with the ticket in it, so that this holds without a network too. It does not start the app.
#
#   bash packaging/macos/check.sh Buddy.app
set -euo pipefail

codesign --verify --strict --verbose=2 "$1"
signature=$(codesign --display --verbose=4 "$1" 2>&1)
echo "$signature"
for part in '^Authority=Developer ID Application: ' '^CodeDirectory .*[(,]runtime[),]' '^Timestamp='; do
    grep -q "$part" <<< "$signature" || { echo "::error::The signature has no $part" >&2; exit 1; }
done
# Without this right and this text, macOS does not ask whether Buddy may select a tab in Terminal.
rights=$(codesign --display --entitlements - --xml "$1" 2> /dev/null) || true
grep -q 'com.apple.security.automation.apple-events' <<< "$rights" ||
    { echo "::error::The app has no right to ask for Terminal" >&2; exit 1; }
plutil -extract NSAppleEventsUsageDescription raw "$1/Contents/Info.plist"
xcrun stapler validate "$1"
# What Gatekeeper says. It names the source also where it is turned off.
said=$(spctl --assess --type execute --verbose=2 "$1" 2>&1) || { echo "$said" >&2; exit 1; }
echo "$said"
grep -qx 'source=Notarized Developer ID' <<< "$said" || { echo "::error::Gatekeeper does not know it as notarized" >&2; exit 1; }
