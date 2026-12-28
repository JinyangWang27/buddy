#!/bin/sh
# Packs a folder as a release has it, and writes the sum beside it.
#
#   sh packaging/pack.sh DIR/buddy-VERSION-TARGET
#
# That makes DIR/buddy-VERSION-TARGET.tar.gz, or .zip for Windows, and the same name with .sha256. The folder goes.
set -eu

if [ $# -ne 1 ] || [ ! -d "$1" ]; then echo "usage: pack.sh FOLDER" >&2; exit 2; fi
cd "$(dirname "$1")"
name=$(basename "$1")
case $name in
    # The tar of Windows writes zip files, which its Explorer opens. The one of Git Bash does not.
    *-windows-*)
        archive=$name.zip
        "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -a -cf "$archive" "$name"
        ;;
    # Without the variable, the tar of macOS adds a file ._NAME for the attributes of each file that has some.
    *)
        archive=$name.tar.gz
        COPYFILE_DISABLE=1 tar -czf "$archive" "$name"
        ;;
esac
rm -r "$name"
if command -v sha256sum > /dev/null; then sum=$(sha256sum "$archive"); else sum=$(shasum -a 256 "$archive"); fi
# Two spaces on each system, as `shasum -c` and release.yml expect it.
printf '%s  %s\n' "${sum%% *}" "$archive" > "$archive.sha256"
cat "$archive.sha256"
