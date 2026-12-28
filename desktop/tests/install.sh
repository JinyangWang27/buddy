#!/usr/bin/env bash
# Installs the pet on macOS or Linux the way desktop/README.md says, and starts it.
#
#   bash desktop/tests/install.sh DIR
#
# DIR holds the archives of the program and of the pet for this machine. The commands come out of the README, so one
# that does not work as written fails here. Two things differ: they fetch from DIR, and their version is that of the
# archives. This installs packages and replaces the pet of whoever runs it, so it runs only where `CI` is set.
set -euo pipefail

fail() {
    echo "FAILED: $*" >&2
    exit 1
}

[ -n "${CI:-}" ] || fail "this replaces your own pet. On a machine where that does no harm, set CI=1"
dist=$(cd "$1" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
version=$(cd "$dist" && ls buddy-desktop-*.tar.gz | sed -n '1s/^buddy-desktop-\([0-9.]*\)-.*/\1/p')
[ -n "$version" ] || fail "no archive in $dist"

# The block of the section "Install" that holds this text.
block() {
    awk -v text="$1" '
        /^## / { is_install = ($0 == "## Install") }
        !is_install { next }
        !is_code && /^```sh$/ { is_code = 1; block = ""; next }
        is_code && /^```$/ { is_code = 0; if (index(block, text)) printf "%s", block; next }
        is_code { block = block $0 "\n" }
    ' "$root/desktop/README.md" > "$work/block"
    [ -s "$work/block" ] || fail "the README has no commands with $1"
    cat "$work/block"
}

# Runs the commands that fetch the pet, with files of DIR where a release has them.
fetch() {
    repository=$(sed -n 's/^repository = "\(.*\)"$/\1/p' "$root/Cargo.toml")
    block "$1" > "$work/written"
    # shellcheck disable=SC2016
    sed -e "s/^version=.*/version=$version/" -e "s#$repository/releases/download/v\$version/#file://$dist/#" \
        "$work/written" > "$work/install"
    if grep -q 'https:' "$work/install"; then fail "an address of the README is not that of a release"; fi
    echo "== The commands of the README"
    cat "$work/written"
    mkdir "$work/downloads"
    (cd "$work/downloads" && sh -eu "$work/install")
}

# Where the pet has to find it, without a `PATH` that names the folder.
put_buddy() {
    tar -xzf "$dist/buddy-$version-$1.tar.gz" -C "$work"
    mkdir -p ~/.local/bin
    cp "$work/buddy-$version-$1/buddy" ~/.local/bin/
}

case $(uname -s) in
    Darwin)
        put_buddy "$(uname -m | sed s/arm64/aarch64/)-apple-darwin"
        fetch universal-apple-darwin
        app=~/Applications/Buddy.app
        codesign --verify --strict "$app"
        [ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$version" ] ||
            fail "the app has another version"
        # The commands opened it. It has found `buddy` once it reads its stream.
        for _ in $(seq 60); do
            pet=$(pgrep -f "$app/Contents/MacOS/" || true)
            if [ -n "$pet" ] && pgrep -P "$pet" -f "buddy frames" > /dev/null; then
                kill "$pet"
                echo "The pet runs, and reads what buddy tells. It has these folders:"
                ls -d ~/Library/*/com.github.jinyangwang27.buddy*
                exit 0
            fi
            sleep 1
        done
        ps ax | grep -i buddy >&2
        fail "the pet does not run, or has no buddy"
        ;;
    Linux)
        # A container has no sudo, and needs none.
        command -v sudo > /dev/null || {
            printf '#!/bin/sh\nexec "$@"\n' > /usr/local/bin/sudo
            chmod +x /usr/local/bin/sudo
        }
        if command -v pacman > /dev/null; then
            pacman -Syu --noconfirm > "$work/packages"
            block "sudo pacman" | sed 's/$/ --noconfirm/' > "$work/libraries"
            # Arch lets Sway raise its own priority, which a container does not allow, so that it would not start there.
            sway="eval pacman -S --noconfirm sway dbus procps-ng && setcap -r /usr/bin/sway"
        else
            apt-get update > "$work/packages"
            block "sudo apt" | sed 's/$/ --yes/' > "$work/libraries"
            sway="apt-get install --yes --no-install-recommends curl ca-certificates sway dbus procps"
        fi
        echo "== The libraries of the README"
        cat "$work/libraries"
        export DEBIAN_FRONTEND=noninteractive
        sh -eu "$work/libraries" >> "$work/packages" 2>&1 || { tail -n 20 "$work/packages"; exit 1; }
        # Only what the README names has been installed so far, so this shows that nothing is left out.
        tar -xzf "$dist/buddy-desktop-$version-$(uname -m)-unknown-linux-gnu.tar.gz" -C "$work"
        if ldd "$work/buddy-desktop-$version-$(uname -m)-unknown-linux-gnu/buddy-desktop" | grep 'not found'; then
            fail "the README does not name each library"
        fi
        $sway >> "$work/packages" 2>&1 || { tail -n 20 "$work/packages"; exit 1; }
        put_buddy "$(uname -m)-unknown-linux-musl"
        fetch unknown-linux-gnu
        entry=~/.local/share/applications/buddy-desktop.desktop
        program=$(sed -n 's/^Exec=//p' "$entry")
        [ "$program" = ~/.local/bin/buddy-desktop ] || fail "the entry of the launcher starts $program"
        bash "$root/desktop/tests/sway.sh" "$program" ~/.local/bin/buddy
        ;;
    *) fail "no archive for $(uname -s)" ;;
esac
