#!/bin/sh
# Writes a made-up log, so that a Buddy has a level without the work for it.
#
#   sh desktop/tests/level.sh DIR LEVEL
#
# DIR is a data directory for trying things out, and never your own: every device that syncs with that would get the
# events. A pet that runs with BUDDY_HOME=DIR follows within a second, also to a lower level.
set -eu

[ $# = 2 ] || { sed -n '2,7s/^# \{0,1\}//p' "$0" >&2; exit 2; }
device=00000000-0000-4000-8000-0000000000aa
log=$1/events/$device.jsonl
if [ ! -e "$log" ] && ls "$1"/events/*.jsonl > /dev/null 2>&1; then
    echo "$1 has events that this did not make, so nothing was written" >&2
    exit 1
fi
mkdir -p "$1/events"
# A turn earns 10 XP, and level n starts at 50 × n × (n − 1) XP. One session has 100 turns of ten seconds on each day
# from 2026-01-01 on, and no more of them would count.
awk -v device="$device" -v turns="$((5 * $2 * ($2 - 1)))" '
    function event(n, at, kind) {
        printf "{\"v\":1,\"id\":\"00000000-0000-4000-8000-%012d\",\"device\":\"%s\",\"device_label\":\"made-up\",", n, device
        printf "\"at\":%.0f,\"host\":\"claude\",\"session\":\"s\",\"project\":\"web\",\"kind\":\"%s\"}\n", at * 1000, kind
    }
    BEGIN {
        for (turn = 0; turn < turns; turn++) {
            at = 1767225600 + int(turn / 100) * 86400 + turn % 100 * 60
            event(2 * turn, at, "working")
            event(2 * turn + 1, at + 10, "finished")
        }
    }' > "$log.new"
mv "$log.new" "$log"
