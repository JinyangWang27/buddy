#!/bin/sh
# Asks a real ccusage about the made-up sessions in `home/` and writes its answers anew.
# Usage: sh tests/ccusage/record.sh PATH_OF_CCUSAGE
set -eu
program=$1
here=$(cd "$(dirname "$0")" && pwd)
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
echo '{}' > "$folder/ccusage.json"
cd "$folder"
# Without the variables of the user, some of which name other folders with sessions.
ask() {
  env -i HOME="$here/home" PATH="$PATH" CCUSAGE_TELEMETRY_DISABLED=1 "$program" "$@"
}
ask --version > "$here/version.txt"
# The line is words for the shell to split.
ask $(cat "$here/question.txt") > "$here/daily.json"
for day in 2026-12-30 2026-12-31 2027-01-01; do
  ask $(cat "$here/question-day.txt") --since $day --until $day > "$here/day-$day.json"
done
