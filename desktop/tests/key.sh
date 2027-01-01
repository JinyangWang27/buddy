#!/usr/bin/env bash
# Presses the key for the next session on a Mac while the Finder is in front.
#
#   bash desktop/tests/key.sh PET BUDDY
#
# PET is the program inside `Buddy.app`. The key has to open the bottle of a session that waits, and nothing while it is
# turned off. While the pet has it, no other app can keep it to itself. If another app does so first, it stays there, and
# if that one shares it, the pet gets it. The pet has settings and a data directory of its own, but one that runs has to
# be closed first. Whoever runs this has to allow the terminal to control the Mac, under Privacy & Security >
# Accessibility, because it types.
set -euo pipefail

pet=$1
buddy=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
work=$(mktemp -d)
finish() {
    # shellcheck disable=SC2046
    kill $(jobs -p) 2>/dev/null || true
    rm -rf "$work"
}
trap finish EXIT
PATH="$(dirname "$buddy"):$PATH"
export PATH

fail() {
    echo "FAILED: $1" >&2
    screencapture -x "${BUDDY_PICTURES:-$work}/key-failed.png" || true
    exit 1
}

# Another app that wants Control, Shift, Command and B, for itself or, with the argument `shared`, not only for itself. It
# says what came of it. If it got the key, it keeps that until it is ended, and without an argument it only tries.
cat >"$work/rival.swift" <<'END'
import Carbon
var key: EventHotKeyRef?
let held = UInt32(controlKey | shiftKey | cmdKey)
let id = EventHotKeyID(signature: 1, id: 1)
let isShared = CommandLine.arguments.contains("shared")
let options = OptionBits(isShared ? kEventHotKeyNoOptions : kEventHotKeyExclusive)
let status = RegisterEventHotKey(UInt32(kVK_ANSI_B), held, id, GetApplicationEventTarget(), options, &key)
print(status)
fflush(stdout)
while status == noErr && CommandLine.arguments.count > 1 { sleep(60) }
END
swiftc -o "$work/rival" "$work/rival.swift"

press() {
    osascript -e 'tell application "System Events" to key code 11 using {control down, shift down, command down}'
}

# start HOME SETTINGS: a pet with one session that waits.
start() {
    export BUDDY_HOME=$1 BUDDY_DESKTOP_HOME=$1/desktop
    mkdir -p "$BUDDY_DESKTOP_HOME"
    echo "$2" >"$BUDDY_DESKTOP_HOME/settings.json"
    echo '{"session_id":"s1","cwd":"/work/web","hook_event_name":"Notification","notification_type":"permission_prompt"}' |
        "$buddy" hook claude
    "$pet" &
    running=$!
    # It is asked to take the key before it starts to read the sessions.
    for _ in $(seq 100); do
        if pgrep -P "$running" -f frames >/dev/null; then
            sleep 2
            return
        fi
        sleep 0.2
    done
    fail "the pet does not read the sessions"
}
stop() {
    kill "$running"
    wait "$running" 2>/dev/null || true
    sleep 1
}
is_opened() {
    for _ in $(seq "$1"); do
        if grep -q '"opened"' "$BUDDY_HOME"/events/*.jsonl; then return; fi
        sleep 0.2
    done
    return 1
}

open -b com.apple.finder
start "$work/off" '{}'
press
if is_opened 15; then fail "a key that is off opened a bottle"; fi
stop

start "$work/on" '{"shortcut_on":true}'
[ "$("$work/rival")" != 0 ] || fail "the pet does not have the key"
press
is_opened 50 || fail "the key opened nothing"
stop

for kind in exclusive shared; do
    rm -f "$work/status"
    "$work/rival" "$kind" >"$work/status" &
    rival=$!
    for _ in $(seq 100); do
        [ ! -s "$work/status" ] || break
        sleep 0.1
    done
    [ "$(cat "$work/status")" = 0 ] || fail "the pet did not give the key back"
    start "$work/$kind" '{"shortcut_on":true}'
    [ -z "${BUDDY_PICTURES:-}" ] || screencapture -x "$BUDDY_PICTURES/key-$kind.png"
    press
    if [ "$kind" = exclusive ]; then
        if is_opened 15; then fail "the pet took part in the key that another app keeps to itself"; fi
    else
        is_opened 50 || fail "the pet does not get the key that another app shares"
    fi
    stop
    kill "$rival"
    # The next one can have the key only once this one has ended.
    wait "$rival" 2>/dev/null || true
done
echo "The key opened the bottle, only while it was on and no other app kept it to itself"
