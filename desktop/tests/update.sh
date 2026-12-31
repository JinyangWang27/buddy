#!/usr/bin/env bash
# Updates the pet on a Mac by a click in its menu, from a made-up release on this machine.
#
#   bash desktop/tests/update.sh BUDDY_APP BUDDY
#
# The apps are signed with a certificate that is made here, so what Apple's own service says about them is the one thing
# that this cannot try. The mouse and the keys are those of the system. A good release has to replace the app and
# `~/.local/bin/buddy` and start again. One that somebody else signed, that is an older app under a new name or that needs
# a later macOS has to change nothing. And if the new app does not run, the old one has to come back. The old app is
# started as users start it, by hand and at login. This replaces the pet of whoever runs it,
# so it runs only where `CI` is set. The terminal needs the permission to control the Mac.
set -euo pipefail

fail() {
    echo "FAILED: $*" >&2
    screencapture -x "${BUDDY_PICTURES:-$work}/update-failed.png" || true
    osascript -e 'tell application "System Events" to get value of static texts of window 1 of (first process whose name is "buddy-desktop")' >&2 || true
    # shellcheck disable=SC2009
    ps -wwaxo pid=,args= | grep -i buddy >&2 || true
    ls -lA "$HOME/Applications" >&2 || true
    exit 1
}

work=$(mktemp -d)
[ -n "${CI:-}" ] || fail "this replaces your own pet. On a machine where that does no harm, set CI=1"
built=$1
buddy=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
root=$(cd "$(dirname "$0")/../.." && pwd)
app=$HOME/Applications/Buddy.app
program=$app/Contents/MacOS/buddy-desktop
own=$HOME/.local/bin/buddy
new=99.0.0
keychain=$work/test.keychain-db
agent="buddy-update-test"
searched=()
while IFS= read -r line; do
    line=${line#*\"}
    searched+=("${line%\"*}")
done < <(security list-keychains -d user)
finish() {
    launchctl bootout "gui/$UID/$agent" 2> /dev/null || true
    pkill -f "$program" || true
    # shellcheck disable=SC2046
    kill $(jobs -p) 2> /dev/null || true
    security list-keychains -d user -s ${searched[@]+"${searched[@]}"} || true
    security delete-keychain "$keychain" 2> /dev/null || true
    rm -rf "$work" "$app"
}
trap finish EXIT

# Makes a certificate for code, and prints how codesign finds it.
certificate() {
    printf '[req]\ndistinguished_name=n\nprompt=no\nx509_extensions=e\n[n]\nCN=%s\n[e]\n%s\n%s\n%s\n' "$1" \
        basicConstraints=critical,CA:false keyUsage=critical,digitalSignature extendedKeyUsage=critical,codeSigning > "$work/request"
    /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$work/request" -keyout "$work/key" -out "$work/$1.pem" 2> /dev/null
    /usr/bin/openssl pkcs12 -export -inkey "$work/key" -in "$work/$1.pem" -passout pass:secret -out "$work/$1.p12"
    security import "$work/$1.p12" -k "$keychain" -f pkcs12 -P secret -T /usr/bin/codesign > /dev/null
    security set-key-partition-list -S apple-tool:,apple: -s -k secret "$keychain" > /dev/null
    /usr/bin/openssl x509 -in "$work/$1.pem" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g'
}
security create-keychain -p secret "$keychain"
security unlock-keychain -p secret "$keychain"
# codesign finds a certificate only in a keychain that is searched.
security list-keychains -d user -s "$keychain" ${searched[@]+"${searched[@]}"}
owner=$(certificate owner)
stranger=$(certificate stranger)

sign() {
    codesign --force --options runtime --entitlements "$root/desktop/src-tauri/Entitlements.plist" \
        --keychain "$keychain" --sign "$1" "$2"
}

# GitHub, as far as the pet asks it.
releases=$work/releases
mkdir -p "$releases"
cat > "$work/github.py" <<'END'
import functools
import http.server
import sys

VERSION, FOLDER = sys.argv[1:]

class GitHub(http.server.SimpleHTTPRequestHandler):
    def do_HEAD(self):
        if self.path == "/releases/latest":
            self.send_response(302)
            self.send_header("Location", f"/releases/tag/v{VERSION}")
            self.end_headers()
        elif self.path == f"/releases/tag/v{VERSION}":
            self.send_response(200)
            self.end_headers()
        else:
            super().do_HEAD()

    def translate_path(self, path):
        return super().translate_path(path.removeprefix(f"/releases/download/v{VERSION}"))

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(GitHub, directory=FOLDER))
print(server.server_port, flush=True)
server.serve_forever()
END
python3 "$work/github.py" "$new" "$releases" > "$work/port" 2> "$work/asked" &
until [ -s "$work/port" ]; do sleep 0.1; done
address=http://127.0.0.1:$(cat "$work/port")/releases

# release IDENTITY VERSION [PROGRAM] [MACOS]: a release whose app has this version and, if given, this program, and needs
# this macOS.
release() {
    rm -rf "${releases:?}"/*
    target=$(uname -m | sed s/arm64/aarch64/)-apple-darwin
    folder=$releases/buddy-$new-$target
    mkdir "$folder"
    # The one that was built, under another version.
    printf '#!/bin/sh\n[ "$1" = --version ] && { echo "buddy %s"; exit; }\nexec "%s" "$@"\n' "$new" "$buddy" > "$folder/buddy"
    chmod +x "$folder/buddy"
    sh "$root/packaging/pack.sh" "$folder" > /dev/null
    folder=$releases/buddy-desktop-$new-universal-apple-darwin
    mkdir "$folder"
    ditto "$built" "$folder/Buddy.app"
    [ -z "${3:-}" ] || cp "$3" "$folder/Buddy.app/Contents/MacOS/buddy-desktop"
    /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $2" "$folder/Buddy.app/Contents/Info.plist"
    [ -z "${4:-}" ] || /usr/libexec/PlistBuddy -c "Set :LSMinimumSystemVersion $4" "$folder/Buddy.app/Contents/Info.plist"
    cat "$releases"/buddy-"$new"-*.sha256 > "$folder/Buddy.app/Contents/Resources/buddy.sha256"
    sign "$1" "$folder/Buddy.app"
    sh "$root/packaging/pack.sh" "$folder" > /dev/null
    echo npm > "$releases/buddy-pet-$new.tgz"
}

cat > "$work/hand.swift" <<'END'
import Cocoa
// hand PID: a right click on the pet, which stands at the bottom right of its window, also with a bubble beside it.
let id = Int32(CommandLine.arguments[1])!
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
let own = all.filter { $0[kCGWindowOwnerPID as String] as? Int32 == id && $0[kCGWindowLayer as String] as? Int != 25 }
guard let window = own.first,
    let frame = CGRect(dictionaryRepresentation: window[kCGWindowBounds as String] as! CFDictionary)
else { print("no window"); exit(1) }
let at = CGPoint(x: frame.maxX - 56, y: frame.maxY - 30)
print(frame, at)
let hold = UInt32(CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : "400")! * 1000
func post(_ type: CGEventType, _ button: CGMouseButton, _ pause: UInt32 = 400_000) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)!.post(tap: .cghidEventTap)
    usleep(pause)
}
post(.mouseMoved, .left)
usleep(800_000)
post(.rightMouseDown, .right, hold)
post(.rightMouseUp, .right)
END
swiftc -o "$work/hand" "$work/hand.swift"

export BUDDY_HOME=$work/home BUDDY_DESKTOP_HOME=$work/desktop BUDDY_DESKTOP_RELEASES=$address
by_hand() {
    open --stderr "$work/pet.log" --env BUDDY_HOME="$BUDDY_HOME" --env BUDDY_DESKTOP_HOME="$BUDDY_DESKTOP_HOME" \
        --env BUDDY_DESKTOP_RELEASES="$BUDDY_DESKTOP_RELEASES" "$app"
}
# As `Open at login` does it. launchd ends what belongs to such an app together with it.
at_login() {
    launchctl bootout "gui/$UID/$agent" 2> /dev/null || true
    cat > "$work/agent.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$agent</string>
<key>ProgramArguments</key><array><string>$program</string><string>--at-login</string></array>
<key>RunAtLoad</key><true/>
<key>EnvironmentVariables</key><dict>
<key>BUDDY_HOME</key><string>$BUDDY_HOME</string>
<key>BUDDY_DESKTOP_HOME</key><string>$BUDDY_DESKTOP_HOME</string>
<key>BUDDY_DESKTOP_RELEASES</key><string>$BUDDY_DESKTOP_RELEASES</string>
</dict></dict></plist>
END
    launchctl bootstrap "gui/$UID" "$work/agent.plist"
}

# update NAME START: starts the old app in this way, with a session that has finished, chooses the item and accepts.
now() { python3 -c 'import sys,time; print(int(time.time()*1000)%10000000, "script", sys.argv[1])' "$1"; }
update() {
    rm -rf "$app"
    mkdir -p "$(dirname "$app")" "$(dirname "$own")"
    ditto "$built" "$app"
    sign "$owner" "$app"
    before=$(codesign -dvvv "$app" 2>&1 | grep '^CDHash=')
    rm -f "$own"
    cp "$buddy" "$own"
    echo '{"session_id":"s1","cwd":"/work/web","hook_event_name":"Stop"}' | "$buddy" hook claude
    "$2"
    for _ in $(seq 50); do
        old=$(pgrep -f "^$program" || true)
        [ -z "$old" ] || break
        sleep 0.2
    done
    [ -n "$old" ] || fail "the pet did not start"
    for _ in $(seq 100); do
        if pgrep -P "$old" -f frames > /dev/null; then break; fi
        sleep 0.2
    done
    sleep 3
    now "hand"
    "$work/hand" "$old" || fail "the pet has no window"
    now "hand done"
    sleep 1
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-$1-menu.png"
    now "types"
    osascript -e 'tell application "System Events" to keystroke "Check"' -e 'tell application "System Events" to key code 36'
    now "typed"
    sleep 4
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-$1-question.png"
    osascript -e 'tell application "System Events" to key code 36'
}
version_of() { /usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$1/Contents/Info.plist"; }
# With this argument, which only a start by the update has.
runs_with() { pgrep -f "^$program $1\$" > /dev/null; }
wait_for() {
    for _ in $(seq 180); do
        if "$@"; then return; fi
        sleep 0.5
    done
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-late.png"
    cat "$work/asked" >&2
    fail "it did not come to this: $*"
}
is_tidy() { [ -z "$(find "$(dirname "$app")" "$(dirname "$own")" -maxdepth 1 -name '.[Bb]uddy*')" ]; }

if [ "$ROUNDS" = 0 ]; then
    # How long may the right button be held so that the menu stays?
    : > "$work/pet.log"
    ditto "$built" "$app"
    mkdir -p "$(dirname "$own")"
    cp "$buddy" "$own"
    echo '{"session_id":"s1","cwd":"/work/web","hook_event_name":"Stop"}' | "$buddy" hook claude
    by_hand
    sleep 12
    old=$(pgrep -f "^$program")
    for _ in 1 2 3; do
        for hold in 50 200 300 400 450 500 550 600 700 900 1200; do
            before=$(grep -c 'menu opens' "$work/pet.log" || true)
            shut=$(grep -c 'menu closed' "$work/pet.log" || true)
            "$work/hand" "$old" $hold > /dev/null
            sleep 1
            echo "HOLD $hold ms: opened $(( $(grep -c 'menu opens' "$work/pet.log" || true) - before )), closed by itself $(( $(grep -c 'menu closed' "$work/pet.log" || true) - shut ))"
            [ $hold != 1200 ] || screencapture -x "$BUDDY_PICTURES/hold.png"
            osascript -e 'tell application "System Events" to key code 53'
            sleep 1
        done
    done
    cat "$work/pet.log"
    exit
fi
release "$stranger" "$new"
for round in $(seq "$ROUNDS"); do
    echo "== round $round"
    rm -f "$BUDDY_PICTURES"/*
    : > "$work/pet.log"
    : > "$work/asked"
    update stranger by_hand
    ok=
    for _ in $(seq 40); do
        if grep -aq "GET /releases/download/.*/buddy-desktop-" "$work/asked"; then ok=1; break; fi
        sleep 0.5
    done
    sleep 3
    cat "$work/pet.log"
    if [ -z "$ok" ]; then
        echo "== MISSED in round $round"
        tr -d '\0' < "$work/asked"
        screencapture -x "$BUDDY_PICTURES/update-stranger-late.png"
        for p in "$BUDDY_PICTURES"/*.png; do
            sips -Z 900 -s format jpeg -s formatOptions 40 "$p" --out "$work/x.jpg" > /dev/null
            echo "PIC $(basename "$p") $(base64 -i "$work/x.jpg" | tr -d '\n')"
        done
    else
        echo "== FINE in round $round"
    fi
    pkill -f "$program" || true
done
