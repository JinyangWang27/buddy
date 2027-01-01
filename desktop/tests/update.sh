#!/usr/bin/env bash
# Updates the pet on a Mac by a click in its menu, from a made-up release on this machine.
#
#   bash desktop/tests/update.sh BUDDY_APP BUDDY
#
# The apps are signed with a certificate that is made here, so what Apple's own service says about them is the one thing
# that this cannot try. The menu is opened and clicked with the mouse of the system. A good release has to replace the app
# and `~/.local/bin/buddy` and start again. One that somebody else signed, that is an older app under a new name or that
# needs a later macOS has to change nothing. And if the new app does not run, the old one has to come back. The old app is
# started as users start it, by hand and at login. This replaces the pet of whoever runs it, so it runs only where `CI` is
# set. The terminal needs the permission to control the Mac.
set -euo pipefail

fail() {
    echo "FAILED: $*" >&2
    screencapture -x "${BUDDY_PICTURES:-$work}/update-failed.png" || true
    osascript -e 'tell application "System Events" to get value of static texts of windows of (first process whose name is "UserNotificationCenter")' >&2 || true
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
// What a user does with the mouse, and sees before the next step. Each ends once that is there, or says what is not.
//
//   hand PID menu            a right click on the pet, which opens its menu
//   hand PID choose TITLE    a click on the item of the menu with this title
//   hand PID answer TITLE    a press on the button with this title, in the question or the note that the pet shows
let id = Int32(CommandLine.arguments[1])!

func fail(_ why: String) -> Never { print("the hand:", why); exit(1) }
@discardableResult
func wait<T>(_ why: String, _ look: () -> T?) -> T {
    let deadline = Date() + 30
    while Date() < deadline {
        if let found = look() { return found }
        usleep(50_000)
    }
    fail(why)
}
// Those of the pet on the screen, from front to back, with their layers.
func windows() -> [(layer: Int, frame: CGRect)] {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    return all.filter { $0[kCGWindowOwnerPID as String] as? Int32 == id }.map {
        let frame = CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary)!
        return ($0[kCGWindowLayer as String] as! Int, frame)
    }
}
func menu() -> CGRect? { windows().first { $0.layer == CGWindowLevelForKey(.popUpMenuWindow) }?.frame }
// The button is held for a moment only. If the right one is held for about half a second, macOS closes the menu as soon as
// it is released, because it takes that for one long press to an item.
func post(_ type: CGEventType, _ button: CGMouseButton, _ at: CGPoint) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)!.post(tap: .cghidEventTap)
    usleep(50_000)
}
func value(_ element: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}
func middle(_ element: AXUIElement) -> CGPoint? {
    guard let place = value(element, kAXPositionAttribute), let size = value(element, kAXSizeAttribute) else { return nil }
    var (at, room) = (CGPoint.zero, CGSize.zero)
    AXValueGetValue(place as! AXValue, .cgPoint, &at)
    AXValueGetValue(size as! AXValue, .cgSize, &room)
    return CGPoint(x: at.x + room.width / 2, y: at.y + room.height / 2)
}
// An app that hangs must not hold this up for longer than `wait` does.
AXUIElementSetMessagingTimeout(AXUIElementCreateSystemWide(), 1)
let app = AXUIElementCreateApplication(id)
// The question of an app without a window of its own for it, as the pet, is shown by this program of the system.
func question() -> AXUIElement? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    let shown = all.first { $0[kCGWindowOwnerName as String] as? String == "UserNotificationCenter" }
    return (shown?[kCGWindowOwnerPID as String] as? Int32).map(AXUIElementCreateApplication)
}
func element(at place: CGPoint, in root: AXUIElement) -> AXUIElement? {
    var found: AXUIElement?
    AXUIElementCopyElementAtPosition(root, Float(place.x), Float(place.y), &found)
    return found
}
func says(_ element: AXUIElement?, _ title: String) -> Bool {
    element.flatMap { value($0, kAXTitleAttribute) as? String } == title
}
// Where to click on the item of the open menu. The menu is no child of the app, so this asks what is at each place in it.
func item(_ title: String) -> CGPoint? {
    guard let menu = menu() else { return nil }
    for y in stride(from: menu.minY + 4, to: menu.maxY, by: 8) {
        guard let found = element(at: CGPoint(x: menu.midX, y: y), in: app), says(found, title) else { continue }
        // The system can show a question of its own above the menu, and the click would go to that.
        return middle(found).flatMap { says(element(at: $0, in: AXUIElementCreateSystemWide()), title) ? $0 : nil }
    }
    return nil
}
func button(_ title: String, in root: AXUIElement) -> AXUIElement? {
    if value(root, kAXRoleAttribute) as? String == kAXButtonRole, says(root, title) { return root }
    let children = value(root, kAXChildrenAttribute) as? [AXUIElement] ?? []
    return children.lazy.compactMap { button(title, in: $0) }.first
}
func button(_ title: String) -> AXUIElement? { question().flatMap { button(title, in: $0) } }

switch CommandLine.arguments[2] {
case "menu":
    // The pet stands at the bottom right of its window, also with a bubble beside it. Its icon has another window.
    let window = wait("the pet has no window") {
        windows().first { $0.layer != CGWindowLevelForKey(.statusWindow) }?.frame
    }
    let at = CGPoint(x: window.maxX - 56, y: window.maxY - 30)
    print("the pet is at", window, "and the click at", at)
    post(.mouseMoved, .left, at)
    // The window takes the mouse once the app has seen it there, which it looks for four times a second.
    usleep(1_200_000)
    post(.rightMouseDown, .right, at)
    post(.rightMouseUp, .right, at)
    print("the menu is at", wait("no menu opens after a right click on the pet", menu))
case "choose":
    let title = CommandLine.arguments[3]
    let at = wait("the menu has nothing to click that says \(title)") { item(title) }
    print(title, "is at", at)
    post(.mouseMoved, .left, at)
    post(.leftMouseDown, .left, at)
    post(.leftMouseUp, .left, at)
    wait("the menu stays open after a click on \(title)") { menu() == nil ? () : nil }
case "answer":
    let title = CommandLine.arguments[3]
    let found = wait("nobody asks for \(title)") { button(title) }
    AXUIElementPerformAction(found, kAXPressAction as CFString)
    wait("the question stays after \(title)") { button(title) == nil ? () : nil }
    print("answered with", title)
default: fail("it knows menu, choose and answer")
}
END
swiftc -o "$work/hand" "$work/hand.swift"

export BUDDY_HOME=$work/home BUDDY_DESKTOP_HOME=$work/desktop BUDDY_DESKTOP_RELEASES=$address
by_hand() {
    open --env BUDDY_HOME="$BUDDY_HOME" --env BUDDY_DESKTOP_HOME="$BUDDY_DESKTOP_HOME" \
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
    "$work/hand" "$old" menu || fail "the menu does not open"
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-$1-menu.png"
    "$work/hand" "$old" choose "Check for updates…" || fail "the menu does not look for updates"
    "$work/hand" "$old" answer Update || fail "the pet does not ask whether to update"
}
version_of() { /usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$1/Contents/Info.plist"; }
# The pet says that the new version is not there, and the user has read it. The note would stay on the screen when the pet
# ends, and lie over the menu of the next one.
reads_why_not() { "$work/hand" "$old" answer OK || fail "the pet does not say that it was not updated"; }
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

release "$owner" "$new"
update good by_hand
wait_for runs_with --updated
wait_for is_tidy
[ "$(version_of "$app")" = "$new" ] || fail "the app is not the new one"
[ "$("$own" --version)" = "buddy $new" ] || fail "buddy is not the new one"
if kill -0 "$old" 2> /dev/null; then fail "the old app still runs"; fi
sleep 5
[ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-good-after.png"
runs_with --updated || fail "the new app did not stay"
pkill -f "$program"
echo "== A good release replaces both, and the pet comes back"

release "$owner" "$new" /usr/bin/false
update broken at_login
wait_for runs_with --not-updated
reads_why_not
wait_for is_tidy
[ "$("$own" --version)" = "buddy $new" ] || fail "buddy is not the new one, which an older pet can use"
[ "$(codesign -dvvv "$app" 2>&1 | grep '^CDHash=')" = "$before" ] || fail "the app is not the old one"
[ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-broken-after.png"
pkill -f "$program"
echo "== If the new app does not run, the old one comes back"

refuses() {
    : > "$work/asked"
    update "$1" by_hand
    wait_for grep -q "GET /releases/download/.*/buddy-desktop-" "$work/asked"
    reads_why_not
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/update-$1-after.png"
    wait_for is_tidy
    kill -0 "$old" 2> /dev/null || fail "the pet has ended"
    [ "$(codesign -dvvv "$app" 2>&1 | grep '^CDHash=')" = "$before" ] || fail "the app has changed"
    cmp "$buddy" "$own" || fail "buddy has changed"
    pkill -f "$program"
}
release "$stranger" "$new"
refuses stranger
echo "== It refuses an app that somebody else signed"
release "$owner" 0.1.0
refuses older
echo "== It refuses an older app under a new name"
release "$owner" "$new" "" 99.0
refuses later
echo "== It leaves out an app that needs a later macOS"
