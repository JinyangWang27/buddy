#!/usr/bin/env bash
# Starts the pet in Sway, which has wlr-layer-shell, without a graphics card.
#
#   bash desktop/tests/sway.sh PET BUDDY
#
# Nobody looks at the picture. By what the pet tells the compositor, its two surfaces have to come, to go with
# `buddy desktop off` and to come again. It can only follow that switch if it has found a `buddy` to read. Then a second
# start with `--next`, as a key in the configuration of the desktop runs it, has to open the bottle of a session. Last, the
# pet has to remind of another one that has waited for five minutes. No service shows that, but the bus tells of it.
set -euo pipefail

pet=$1
buddy=$2
work=$(mktemp -d)
said=$work/said
session=
# The bus ends without its program, so that goes first.
finish() {
    [ -z "$session" ] || pkill --parent "$session" || true
    # shellcheck disable=SC2046
    kill $(jobs -p) 2> /dev/null || true
    rm -rf "$work"
}
trap finish EXIT
export XDG_RUNTIME_DIR=$work/run BUDDY_HOME=$work/buddy BUDDY_DESKTOP_HOME=$work/settings
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
mkdir -m 700 "$XDG_RUNTIME_DIR"

device=00000000-0000-4000-8000-00000000000a
mkdir -p "$BUDDY_HOME/events"
printf %s "$device" > "$BUDDY_HOME/device-id"

sway --config /dev/null &
export WAYLAND_DISPLAY=wayland-1
for _ in $(seq 100); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep 0.2
done
[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] || { echo "FAILED: Sway did not start" >&2; exit 1; }

# wait_for COUNT PATTERN: until it said that as often as it should.
wait_for() {
    for _ in $(seq 100); do
        [ "$(grep --count "$2" "$said")" = "$1" ] && return
        sleep 0.3
    done
    echo "FAILED: expected $1 times: $2" >&2
    grep --invert-match wl_ "$said" | tail -n 50 >&2
    exit 1
}

# shellcheck disable=SC2016
WAYLAND_DEBUG=client dbus-run-session -- sh -c '
    echo "$DBUS_SESSION_BUS_ADDRESS" > "$1"
    dbus-monitor --session "interface=org.freedesktop.Notifications,member=Notify" &
    exec "$2"
' - "$work/bus" "$pet" > "$said" 2>&1 &
session=$!
wait_for 2 'get_layer_surface(.*"buddy-pet")'
wait_for 0 'layer_surface_v1[#@][0-9]*.destroy()'
"$buddy" desktop off
wait_for 2 'layer_surface_v1[#@][0-9]*.destroy()'
"$buddy" desktop on
wait_for 4 'get_layer_surface(.*"buddy-pet")'

echo '{"session_id":"next","cwd":"/work/web","hook_event_name":"Notification","notification_type":"permission_prompt"}' |
    "$buddy" hook claude
DBUS_SESSION_BUS_ADDRESS=$(cat "$work/bus") timeout 20 "$pet" --next
for _ in $(seq 100); do
    grep --quiet '"opened"' "$BUDDY_HOME"/events/*.jsonl && break
    sleep 0.1
done
grep --quiet '"opened"' "$BUDDY_HOME"/events/*.jsonl || { echo "FAILED: --next opened nothing" >&2; exit 1; }
wait_for 4 'get_layer_surface(.*"buddy-pet")'

# A session of this device that waits, and is due in some seconds. The pet looks by now, so it was not due at the start.
cat >> "$BUDDY_HOME/events/$device.jsonl" << END
{"v":1,"id":"00000000-0000-4000-8000-0000000000e1","device":"$device","device_label":"desk","at":$(($(date +%s) * 1000 - 290000)),"host":"claude","session":"s1","project":"web","kind":"needs_you"}
END
wait_for 1 'string "A session waits for you"'
wait_for 1 'string "claude · web · .* — waiting for you · 5m ago"'
echo "The pet came, went and came again, --next opened the bottle, and it reminded of the other session"
