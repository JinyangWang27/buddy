#!/usr/bin/env bash
# Signs the pet for macOS with a Developer ID, has Apple notarize it, and packs it again with Apple's ticket in it.
#
#   bash packaging/macos/sign.sh DIR/buddy-desktop-VERSION-universal-apple-darwin.tar.gz PROGRAMS
#
# PROGRAMS is a folder with the archives of `buddy` for macOS of the same release. Their sums go into the app. This
# replaces the archive of the pet and its sum, and only once everything has worked. The certificate and the key for Apple's
# service come from the variables below. docs/decisions/031-signing-the-desktop-pet-for-macos.md says how to get them.
# Beside them, this runs only Apple's own tools, and never the app.
set -euo pipefail

fail() {
    echo "::error::$*" >&2
    exit 1
}

missing=
for name in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8; do
    [ -n "${!name:-}" ] || missing="$missing $name"
    # The programs below get what they need, and not all of it.
    export -n "${name?}"
done
[ -z "$missing" ] || fail "The environment signing lacks:$missing. See docs/decisions/031-signing-the-desktop-pet-for-macos.md"

[ $# -eq 2 ] && [ -f "$1" ] && [ -d "$2" ] || { echo "usage: sign.sh ARCHIVE PROGRAMS" >&2; exit 2; }
packaging=$(cd "$(dirname "$0")/.." && pwd)
folder=$(cd "$(dirname "$1")" && pwd)
name=$(basename "$1" .tar.gz)

# Only its owner can look into it.
work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/signing.XXXXXX")
keychain=$work/signing.keychain-db
searched=()
while IFS= read -r line; do
    line=${line#*\"}
    searched+=("${line%\"*}")
done < <(security list-keychains -d user)
clean_up() {
    security list-keychains -d user -s ${searched[@]+"${searched[@]}"} || true
    security delete-keychain "$keychain" 2> /dev/null || true
    rm -rf "$work"
}
trap clean_up EXIT

echo "== The certificate"
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 7200 "$keychain"
security unlock-keychain -p "$password" "$keychain"
base64 --decode <<< "$APPLE_CERTIFICATE" > "$work/certificate.p12" || fail "APPLE_CERTIFICATE is not base64"
security import "$work/certificate.p12" -k "$keychain" -f pkcs12 -P "$APPLE_CERTIFICATE_PASSWORD" \
    -T /usr/bin/codesign > /dev/null || fail "APPLE_CERTIFICATE does not open with APPLE_CERTIFICATE_PASSWORD"
rm "$work/certificate.p12"
# Without this, codesign would open a window that asks for the password of the keychain.
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
# codesign finds the certificates between this one and Apple's root only in a keychain that is searched.
security list-keychains -d user -s "$keychain" ${searched[@]+"${searched[@]}"}
identities=$(security find-identity -v -p codesigning "$keychain" | grep '"Developer ID Application: ' || true)
if [ "$(grep -c . <<< "$identities")" != 1 ]; then
    security find-identity -p codesigning "$keychain"
    fail "APPLE_CERTIFICATE has to hold one valid certificate of the kind Developer ID Application, with its key"
fi
echo "$identities"
identity=$(awk '{ print $2 }' <<< "$identities")
security find-certificate -c "Developer ID Application: " -p "$keychain" | /usr/bin/openssl x509 -noout -enddate

echo "== The signature"
tar -xzf "$1" -C "$work"
app=$work/$name/Buddy.app
[ -d "$app" ] || fail "$1 holds no Buddy.app"
# The pet updates itself, and `buddy` too, which nobody signs. So the signed app says which one belongs to it.
version=${name#buddy-desktop-}
version=${version%-universal-apple-darwin}
sums=$app/Contents/Resources/buddy.sha256
rm -f "$sums"
for arch in aarch64 x86_64; do
    archive=buddy-$version-$arch-apple-darwin.tar.gz
    (cd "$2" && shasum -a 256 -c "$archive.sha256") || fail "$2 has no $archive with its sum"
    (cd "$2" && shasum -a 256 "$archive") >> "$sums"
done
# A new signature has no entitlements but those it is given. That file may have no comments. What it allows is to ask for
# the permission to select a tab in Terminal.
codesign --force --options runtime --entitlements "$packaging/../desktop/src-tauri/Entitlements.plist" --timestamp \
    --keychain "$keychain" --sign "$identity" "$app"
codesign --verify --strict --verbose=2 "$app"

echo "== Apple's answer"
printf '%s\n' "$APPLE_API_KEY_P8" > "$work/key.p8"
account=(--key "$work/key.p8" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")
ditto -c -k --keepParent "$app" "$work/app.zip"
# It may end well although Apple refused the app, so only the status counts.
xcrun notarytool submit "$work/app.zip" "${account[@]}" --wait --timeout 1h --output-format json > "$work/answer" || true
cat "$work/answer"
echo
id=$(plutil -extract id raw -o - "$work/answer" 2> /dev/null) || fail "Apple did not take the app. The lines above say why"
status=$(plutil -extract status raw -o - "$work/answer" 2> /dev/null) || status="not known"
xcrun notarytool log "$id" "${account[@]}" || true
[ "$status" = Accepted ] || fail "Apple did not notarize the app. The state of $id is: $status"
rm "$work/key.p8"

echo "== The ticket"
# Apple's servers can take a moment until they hand it out.
for wait in 10 20 40 80 0; do
    if xcrun stapler staple "$app"; then break; fi
    [ "$wait" != 0 ] || fail "The ticket for $id could not be added to the app"
    sleep "$wait"
done
bash "$packaging/macos/check.sh" "$app"

echo "== The archive"
sh "$packaging/pack.sh" "$work/$name"
mv "$work/$name.tar.gz" "$work/$name.tar.gz.sha256" "$folder/"
