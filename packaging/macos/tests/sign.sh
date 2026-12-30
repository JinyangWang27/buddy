#!/usr/bin/env bash
# Tries packaging/macos/sign.sh without Apple's certificate and without its service.
#
#   bash packaging/macos/tests/sign.sh DIR/buddy-desktop-VERSION-universal-apple-darwin.tar.gz PROGRAMS
#
# The keychain, codesign and the time stamp are real, with certificates made here. Apple's service, its ticket and
# Gatekeeper are stand-ins. No Mac trusts those certificates, so here `security` also names those that are not valid.
set -euo pipefail

fail() {
    echo "FAILED: $*" >&2
    exit 1
}

root=$(cd "$(dirname "$0")/../../.." && pwd)
given=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
name=$(basename "$1" .tar.gz)
programs=$(cd "$2" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

# Makes a certificate for code of this name, and prints it as the secret holds it.
certificate() {
    printf '[req]\ndistinguished_name=n\nprompt=no\nx509_extensions=e\n[n]\nCN=%s\n[e]\n%s\n%s\n%s\n' "$1" \
        basicConstraints=critical,CA:false keyUsage=critical,digitalSignature extendedKeyUsage=critical,codeSigning > request
    # That of the system, because the keychain cannot read what a newer one writes.
    /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config request -keyout key -out certificate 2> /dev/null
    /usr/bin/openssl pkcs12 -export -inkey key -in certificate -passout pass:secret | base64
}

good=$(certificate "Developer ID Application: Nobody (TEST)")
wrong=$(certificate "Apple Development: Nobody (TEST)")

mkdir programs temporary
cat > programs/xcrun <<'END'
#!/usr/bin/env bash
set -euo pipefail
echo "$*" >> "$STAND_IN/calls"
case "$1 $2" in
    "notarytool submit")
        [[ " $* " == *" --key-id KEY --issuer ISSUER "* ]]
        [ "$(cat "$5")" = $'first line\nsecond line' ]
        unzip -l "$3" | grep -q ' Buddy.app/Contents/MacOS/'
        echo "{\"id\":\"1-2-3\",\"status\":\"$(cat "$STAND_IN/status")\",\"message\":\"Processing complete\"}"
        ;;
    "notarytool log") echo '{"issues":null}' ;;
    "stapler staple") echo ticket > "$3/Contents/CodeResources" ;;
    "stapler validate") [ "$(cat "$3/Contents/CodeResources")" = ticket ] ;;
    *) exit 64 ;;
esac
END
printf '#!/bin/sh\necho "Buddy.app: accepted"\necho "source=Notarized Developer ID"\n' > programs/spctl
cat > programs/security <<'END'
#!/usr/bin/env bash
if [ "$1 $2" = "find-identity -v" ]; then set -- "$1" "${@:3}"; fi
exec /usr/bin/security "$@"
END
chmod +x programs/*

# Runs it on a fresh copy of the archive, with these variables in place of the good ones.
sign() {
    rm -rf dist calls
    mkdir dist
    cp "$given" "$given.sha256" dist/
    security list-keychains -d user > before
    status=0
    env PATH="$work/programs:$PATH" STAND_IN="$work" RUNNER_TEMP="$work/temporary" APPLE_CERTIFICATE="$good" \
        APPLE_CERTIFICATE_PASSWORD=secret APPLE_API_ISSUER=ISSUER APPLE_API_KEY=KEY \
        APPLE_API_KEY_P8=$'first line\nsecond line' "$@" \
        bash "$root/packaging/macos/sign.sh" "dist/$name.tar.gz" "$programs" > said 2>&1 || status=$?
    # What it refuses here is no fault of this run.
    sed 's/^::error::/It says: /' said
    security list-keychains -d user | diff before - || fail "the keychains are not as before"
    [ -z "$(ls -A temporary)" ] || fail "something is left behind"
}

# It has to fail, say this, and leave the archive alone.
refuses() {
    [ "$status" != 0 ] || fail "it accepted $1"
    grep -q "$2" said || fail "it does not say: $2"
    cmp "$given" "dist/$name.tar.gz" || fail "the archive has changed"
    cmp "$given.sha256" "dist/$name.tar.gz.sha256" || fail "the sum has changed"
    echo "== It refuses $1"
}

echo Accepted > status
sign
[ "$status" = 0 ] || fail "it did not sign"
(cd dist && shasum -a 256 -c "$name.tar.gz.sha256")
if cmp -s "$given" "dist/$name.tar.gz"; then fail "the archive is the old one"; fi
# Without the ticket and the sums. The one that was given has them too if this job runs again on `main`, after the real
# signing.
files() {
    tar -tvzf "$1" | awk '{ print $1, $NF }' | grep -v -e '/Contents/CodeResources$' -e '/buddy.sha256$' | sort
}
diff <(files "$given") <(files "dist/$name.tar.gz") ||
    fail "the archive holds other files than before, besides the ticket and the sums"
tar -xzf "dist/$name.tar.gz"
PATH="$work/programs:$PATH" STAND_IN=$work bash "$root/packaging/macos/check.sh" "$name/Buddy.app"
(cd "$programs" && shasum -a 256 -c "$work/$name/Buddy.app/Contents/Resources/buddy.sha256")
[ "$(grep -c . "$name/Buddy.app/Contents/Resources/buddy.sha256")" = 2 ] || fail "the app does not name each buddy"
echo "== It signs"

echo Invalid > status
sign
refuses "an app that Apple refuses" "The state of 1-2-3 is: Invalid"
echo Accepted > status
sign APPLE_API_KEY_P8=
refuses "a missing secret" "lacks: APPLE_API_KEY_P8\."
[ ! -e calls ] || fail "it asked Apple without a key"
sign APPLE_CERTIFICATE_PASSWORD=other
refuses "a wrong password" "does not open with"
sign APPLE_CERTIFICATE="$wrong"
refuses "a certificate of another kind" "one valid certificate of the kind Developer ID Application"
[ ! -e calls ] || fail "it asked Apple about an app that is not signed"
# The archives of another build beside the sums of this one.
mkdir wrong
cp "$programs"/buddy-*-apple-darwin.tar.gz* wrong/
for archive in wrong/*.tar.gz; do echo more >> "$archive"; done
programs=$work/wrong
sign
refuses "a buddy that is not the one of its sum" "with its sum"
programs=$work/empty
mkdir empty
sign
refuses "a release without buddy" "with its sum"
[ ! -e calls ] || fail "it asked Apple about an app that is not signed"
