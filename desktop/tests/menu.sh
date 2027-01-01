#!/usr/bin/env bash
# Clicks each kind of item in the menu of the pet, which runs in Sway without a graphics card.
#
#   bash desktop/tests/menu.sh PET BUDDY
#
# A bar of the desktop gets the menu over D-Bus and tells of a click in the same way, so this needs neither a bar nor a
# mouse. After each click, something outside the app has to be so: a file, the answer of `buddy`, a program that was
# started, or what the pet tells the compositor. In the end, every item that could be clicked at any time has to be among
# those that were tried here. So a new one fails this until somebody says what it does. `Any size…` shows only on the
# page, so it is clicked and nothing is looked at. So does an evolution that plays again, but it asks `buddy` first. Linux has no item for the key.
set -euo pipefail
export LC_ALL=C.UTF-8

pet=$1
buddy=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
here=$(cd "$(dirname "$0")" && pwd)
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
unset DISPLAY
# The app opens at login by a file in the home itself, whatever the variables say.
export HOME=$work/home XDG_RUNTIME_DIR=$work/run XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
export BUDDY_HOME=$work/buddy BUDDY_DESKTOP_HOME=$work/settings
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
settings=$BUDDY_DESKTOP_HOME/settings.json
mkdir -m 700 "$XDG_RUNTIME_DIR"
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$work/bin"

# A Buddy whose first evolutions are ready and whose sizes are all unlocked, one session that waits and two that have
# finished.
sh "$here/level.sh" "$BUDDY_HOME" 20
"$buddy" hatch Momo > /dev/null
hook() { echo "{\"session_id\":\"$1\",\"cwd\":\"/work/$1\",$2}" | "$buddy" hook claude; }
hook asks '"hook_event_name":"Notification","notification_type":"permission_prompt"'
for name in one two; do
    hook "$name" '"hook_event_name":"UserPromptSubmit"'
    hook "$name" '"hook_event_name":"Stop"'
done

# What the app starts: the editor, the user's shell, and `buddy`. Nobody opens a file here.
printf '#!/bin/sh\necho "$1" >> "%s"\n' "$work/edited" > "$work/bin/xdg-open"
printf '#!/bin/sh\nfor last; do :; done\nBUDDY_HOME="%s" exec /bin/sh -c "$last"\n' "$BUDDY_HOME" > "$work/bin/shell"
printf '#!/bin/bash\necho "$*" >> "%s"\nexec -a "$0" "%s" "$@"\n' "$work/ran" "$buddy" > "$work/bin/buddy"
chmod +x "$work/bin/xdg-open" "$work/bin/shell" "$work/bin/buddy"
export SHELL=$work/bin/shell PATH=$work/bin:$PATH
# GitHub, which has no release.
mkdir "$work/releases"
python3 -u -m http.server --bind 127.0.0.1 --directory "$work/releases" 0 > "$work/port" 2> "$work/asked" &

sway --config /dev/null 2> /dev/null &
export WAYLAND_DISPLAY=wayland-1
for _ in $(seq 100); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && [ -s "$work/port" ] && break
    sleep 0.1
done
[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] || { echo "FAILED: Sway did not start" >&2; exit 1; }
BUDDY_DESKTOP_RELEASES=http://127.0.0.1:$(sed 's/.* port \([0-9]*\).*/\1/' "$work/port")/releases
export BUDDY_DESKTOP_RELEASES

# shellcheck disable=SC2016
WAYLAND_DEBUG=client dbus-run-session -- sh -c '
    echo "$DBUS_SESSION_BUS_ADDRESS" > "$1"
    exec "$2" --at-login
' - "$work/bus" "$pet" > "$said" 2>&1 &
session=$!

fail() {
    echo "FAILED: $*" >&2
    grep --invert-match wl_ "$said" | tail -n 20 >&2 || true
    menu >&2 || true
    cat "$settings" >&2 || true
    exit 1
}
# until_so WHAT COMMAND...: until the command works.
until_so() {
    local what=$1
    shift
    for _ in $(seq 100); do
        if "$@" > /dev/null 2>&1; then return; fi
        sleep 0.1
    done
    fail "$what"
}

# A second for each answer: other programs on the bus have no such thing and may say nothing.
ask() { gdbus call --session --timeout 1 --dest "$1" --object-path "$2" --method "$3" "${@:4}"; }
bus_says() { ask org.freedesktop.DBus /org/freedesktop/DBus "org.freedesktop.DBus.$1" "${@:2}"; }
item=/org/ayatana/NotificationItem/tray_icon_tray_app_buddy/Menu
# The items as lines: the number, whether it can be clicked, and the text. One that opens others is none.
menu() {
    ask "$app" "$item" com.canonical.dbusmenu.GetLayout 0 -- -1 '[]' |
        grep --only-matching --perl-regexp "\(\d+, \{[^}]*'label': <['\"].*?['\"]>\}" |
        grep --invert-match children-display |
        sed --regexp-extended "s/^\(([0-9]+), \{'enabled': <false>, .*'label': <.(.*).>\}\$/\1 gray \2/
            s/^\(([0-9]+), \{.*'label': <.(.*).>\}\$/\1 item \2/
            s/__/_/g"
}
has_menu() {
    for app in $(bus_says ListNames | grep --only-matching ':[0-9.]*'); do
        if ask "$app" "$item" com.canonical.dbusmenu.GetLayout 0 -- 1 '[]' 2> /dev/null | grep --quiet label; then
            return
        fi
    done
    return 1
}
# number PATTERN: that of the one item with this text.
number() { menu | grep --extended-regexp "^[0-9]+ item $1\$" | cut --delimiter ' ' --fields 1 | grep .; }
tried=()
# click PATTERN: once it is there.
press() { ask "$app" "$item" com.canonical.dbusmenu.Event "$(number "$1" | head -n 1)" clicked '<0>' 0; }
click() {
    until_so "no item: $1" number "$1"
    menu >> "$work/seen"
    until_so "no answer to the click: $1" press "$1"
    tried+=("$1")
}

is_set() { tr -d ' \n' < "$settings" | grep --quiet --fixed-strings -- "$1"; }
is_not_set() { ! is_set "$1"; }
status_says() { "$buddy" status --json | grep --quiet --fixed-strings -- "$1"; }
opened() { [ "$(cat "$BUDDY_HOME"/events/*.jsonl | grep --count '"kind":"opened"')" = "$1" ]; }
surfaces() { [ "$(grep --count "$1" "$said")" = "$2" ]; }
desktop_is() { "$buddy" desktop | grep --quiet "$1"; }
frames() { pgrep --full "^$work/bin/buddy frames\$"; }

until_so "no address of the bus" test -s "$work/bus"
DBUS_SESSION_BUS_ADDRESS=$(cat "$work/bus")
export DBUS_SESSION_BUS_ADDRESS
until_so "no menu" has_menu
until_so "the session is not in the menu" number '.*asks.*'
until_so "the pets are not in the menu" number Dragon

click 'Begin Evolution'
until_so "no evolution" grep --quiet '"kind":"evolved"' -r "$BUDDY_HOME/events"
click 'claude · asks · .* — waiting for you · .*'
until_so "the bottle is not open" opened 1
click 'Open all [0-9]+ finished'
until_so "the finished bottles are not open" opened 3
click 'Take a note…'
until_so "no window for a note" grep --quiet 'set_title("Take a note")' "$said"
# Its page asks for the sessions at each opening, and only once. The item is chosen once more while the window is open.
asked_for_sessions() { [ "$(grep --count --line-regexp 'notes --sessions' "$work/ran")" = "$1" ]; }
until_so "nobody asked for the sessions" asked_for_sessions 1
click 'Take a note…'
until_so "nobody asked for the sessions again" asked_for_sessions 2
click Dragon
until_so "another pet is drawn" status_says '"drawn":{"kind":"species","species":"dragon"}'
# The menu hears of what was evolved with the next answer of `buddy status`, which another pet asks for.
click Evolution
until_so "nobody asked for the evolution again" grep --quiet --line-regexp 'frames --again=evolved' "$work/ran"
click Hatchling
until_so "the form is not chosen" status_says '"chosen":"hatchling"'
click Effects
until_so "the effects are on" status_says '"effects":false'
echo "== What belongs to buddy changes there"

click Small
until_so "another size" is_set '"size":"small"'
click 'Grow with the level'
until_so "it does not grow" is_set '"size":"large"'
click 'Any size…'
click 'After 2 minutes'
until_so "another time" is_set '"remind_after":2'
click 'Read BUDDY_HOME from your shell'
until_so "the shell was not asked" is_set "\"buddy_home\":\"$BUDDY_HOME\""
click 'Edit settings…'
until_so "no editor" grep --quiet --fixed-strings "$settings" "$work/edited"
login() { grep --quiet --recursive -- --at-login "$HOME/.config/autostart"; }
not_login() { ! login; }
click 'Open at login'
until_so "it does not open at login" login
click 'Open at login'
until_so "it still opens at login" not_login
echo "== What belongs to the pet is in its settings"

until_so "no pet" surfaces 'get_layer_surface(.*"buddy-pet")' 2
click 'For 30 minutes'
until_so "it is not hidden" surfaces 'layer_surface_v1[#@][0-9]*.destroy()' 2
click 'Show now'
until_so "it is still hidden" surfaces 'get_layer_surface(.*"buddy-pet")' 4
click 'Show on this device'
until_so "the switch is on" desktop_is off
until_so "it still shows" surfaces 'layer_surface_v1[#@][0-9]*.destroy()' 4
click 'Show on this device \(turned off now\)'
until_so "the switch is off" desktop_is on
until_so "it does not show" surfaces 'get_layer_surface(.*"buddy-pet")' 6
echo "== The pet goes and comes"

# The pet is no such window.
until_so "not one window for a note" surfaces 'get_toplevel(' 1
asked_for_sessions 2 || fail "the sessions were asked for too often"
until_so "no stream" frames
before=$(frames)
click Restart
runs_anew() { [ "$(frames)" != "$before" ] && frames; }
until_so "the old stream runs" runs_anew
click 'Check for updates…'
until_so "nobody asked for a release" grep --quiet 'HEAD /releases/latest' "$work/asked"
click 'Quit Buddy'
until_so "it still runs" sh -c "! kill -0 $session"
session=
echo "== It starts anew, looks for updates and quits"

# These are of a kind that was tried.
tried+=('Begin Awakening' Glint Sprout Ripple Ember Pebble Latest Evolved Medium Large Never 'After (5|15) minutes'
    'For (1 hour|2 hours)' 'claude · (one|two) · .* — finished · .*')
left=$(grep --extended-regexp '^[0-9]+ item ' "$work/seen" | cut --delimiter ' ' --fields 3- | sort --unique |
    grep --extended-regexp --invert-match --line-regexp "$(IFS='|'; echo "${tried[*]}")" || true)
[ -z "$left" ] || { echo "FAILED: nobody tried these items of the menu: $left" >&2; exit 1; }
echo "Every item was clicked, and all but one kind that shows only on the page did what it says"
