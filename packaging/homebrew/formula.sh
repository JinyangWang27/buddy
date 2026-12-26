#!/bin/sh
# Writes the Homebrew formula of a release to stdout, from the sums that the release holds.
#
#   sh packaging/homebrew/formula.sh VERSION DIR > buddy.rb
#
# DIR holds the four files `buddy-VERSION-TARGET.tar.gz.sha256`. README.md beside this says how to get them.
set -eu

[ $# -eq 2 ] || { echo "usage: formula.sh VERSION DIR" >&2; exit 2; }
version=$1
dir=$2
here=$(cd "$(dirname "$0")" && pwd)

fail() {
    echo "formula.sh: $*" >&2
    exit 1
}

case $version in
    "" | *[!0-9.]*) fail "\"$version\" is no version such as 0.2.0, without a v" ;;
esac
formula=$(sed "s/@VERSION@/$version/g" "$here/buddy.rb.in")
for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
    archive=buddy-$version-$target.tar.gz
    [ -f "$dir/$archive.sha256" ] || fail "$dir has no $archive.sha256"
    # One line, as `shasum -a 256` writes it. A sum of another archive must not get in.
    read -r sum name < "$dir/$archive.sha256" || fail "$archive.sha256 is empty"
    [ "$name" = "$archive" ] || fail "$archive.sha256 is about $name"
    case $sum in
        *[!0-9a-f]*) fail "$archive.sha256 holds no SHA-256 sum" ;;
    esac
    [ ${#sum} -eq 64 ] || fail "$archive.sha256 holds no SHA-256 sum"
    formula=$(printf '%s\n' "$formula" | sed "s/@SHA256 $target@/$sum/")
done
case $formula in
    *@VERSION@* | *"@SHA256 "*) fail "buddy.rb.in holds a target that this does not know" ;;
esac
printf '%s\n' "$formula"
