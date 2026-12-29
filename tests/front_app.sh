#!/usr/bin/env bash
# Opens a window of Terminal on a Mac, runs a hook in it, covers it with the Finder, and has `buddy open --raise` bring
# Terminal back. Buddy knows no panes of Terminal, so this is what it does for any other terminal too.
#
#     bash tests/front_app.sh target/debug/buddy
#
# It has a data directory of its own. The window stays open.
set -euo pipefail

buddy=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export BUDDY_HOME="$dir/home"

fail() {
    echo "$1" >&2
    cat "$BUDDY_HOME/panes.json" >&2 || true
    exit 1
}

# Runs a command for up to 30 seconds until it succeeds.
wait_for() {
    for _ in $(seq 60); do
        if "$@"; then return; fi
        sleep 0.5
    done
    fail "gave up: $*"
}

is_front() {
    lsappinfo info -only bundleid "$(lsappinfo front)" | grep -qF "\"$1\""
}

# On a machine that is still busy with starting Terminal, the first look can run out of time.
cat >"$dir/session.command" <<END
#!/bin/sh
for _ in 1 2 3 4 5; do
    echo '{"session_id":"s1","cwd":"/tmp/web","hook_event_name":"Stop"}' | BUDDY_HOME='$BUDDY_HOME' '$buddy' hook claude
    grep -q '"app"' '$BUDDY_HOME/panes.json' && break
    sleep 1
done
touch '$dir/done'
END
chmod +x "$dir/session.command"
open -a Terminal "$dir/session.command"
wait_for test -e "$dir/done"
grep -qF '"terminal":"app","id":"com.apple.Terminal","name":"Terminal"' "$BUDDY_HOME/panes.json" ||
    fail "the hook did not record Terminal"

open -b com.apple.finder
wait_for is_front com.apple.finder
answer=$("$buddy" open --raise)
echo "$answer"
grep -qF '"jump":"unknown","raised":true,"app":"Terminal"' <<<"$answer" || fail "another answer than expected"
wait_for is_front com.apple.Terminal
