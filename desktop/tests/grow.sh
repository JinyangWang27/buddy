#!/usr/bin/env bash
# Lets the level of a made-up Buddy rise and fall while the pet runs in Sway, and looks at the settings of the pet.
#
#   bash desktop/tests/grow.sh PET BUDDY
#
# A pet that is new on a device has to be small, to grow at level 5, and to keep that size at a lower level, also after a
# restart. One that ran before, which only the folder of its web view tells, has to keep the size it had.
set -euo pipefail

pet=$1
PATH="$(cd "$(dirname "$2")" && pwd):$PATH"
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
finish() {
    # shellcheck disable=SC2046
    kill $(jobs -p) 2> /dev/null || true
    rm -rf "$work"
}
trap finish EXIT
unset BUDDY_DESKTOP_HOME DISPLAY
export PATH XDG_RUNTIME_DIR=$work/run
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
mkdir -m 700 "$XDG_RUNTIME_DIR"
sway --config /dev/null &
export WAYLAND_DISPLAY=wayland-1
for _ in $(seq 100); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep 0.2
done

# at_home NAME: a user of its own, with nothing yet.
at_home() {
    export BUDDY_HOME=$work/$1/buddy XDG_CONFIG_HOME=$work/$1/config XDG_DATA_HOME=$work/$1/data
    settings=$XDG_CONFIG_HOME/com.github.jinyangwang27.buddy.desktop/settings.json
}
level() { sh "$here/level.sh" "$BUDDY_HOME" "$1"; }
start() {
    # A bus of its own, or a second pet would find the first and end.
    dbus-run-session -- "$pet" --at-login &
    running=$!
}
stop() {
    pkill --parent "$running" --exact buddy-desktop
    wait "$running" || true
}
# has TEXT: until the settings are this, without spaces.
has() {
    for _ in $(seq 100); do
        [ "$(tr -d ' \n' < "$settings" 2> /dev/null)" = "$1" ] && return
        sleep 0.2
    done
    echo "FAILED: expected the settings $1" >&2
    cat "$settings" >&2
    exit 1
}

at_home new
level 4
start
has '{"unlocked":[],"all_sizes":false,"grows":true,"size":"small"}'
level 5
grown='{"unlocked":["medium_size"],"all_sizes":false,"grows":true,"size":"medium"}'
has "$grown"
level 1
stop
start
# Time to read the lower level, which must change nothing.
sleep 3
has "$grown"
level 10
has '{"unlocked":["medium_size","large_size"],"all_sizes":false,"grows":true,"size":"large"}'
stop

at_home before
level 3
mkdir -p "$XDG_DATA_HOME/com.github.jinyangwang27.buddy.desktop"
start
has '{"unlocked":["medium_size"],"all_sizes":false,"size":"medium"}'
level 10
has '{"unlocked":["medium_size","large_size"],"all_sizes":false,"size":"medium"}'
stop
echo "A new pet grew with its level, and the one from before kept its size"
