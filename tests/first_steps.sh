#!/bin/sh
# Installs Buddy the way README.md says, in a home of its own, and walks its first steps with made-up input.
#
#   sh tests/first_steps.sh archive DIR   from the archive for this machine in DIR, with the commands of the README
#   sh tests/first_steps.sh program FILE  with a program that is installed already
#
# The commands come out of the README, so one that does not work as written fails here. Three things differ: `curl`
# copies from DIR if the address is that of the release, the version is that of the archive, and `buddy connect` gets
# `--yes`, because nobody is there to answer. The first way replaces /usr/local/bin/buddy, so it runs only where `CI`
# is set.
set -eu

how=$1
what=$2
readme=$(cd "$(dirname "$0")/.." && pwd)/README.md
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/home" "$work/stand-ins" "$work/downloads"

fail() {
    echo "FAILED: $*" >&2
    exit 1
}

# holds TEXT PART
holds() {
    case $1 in
        *"$2"*) ;;
        *) fail "expected \"$2\" in: $1" ;;
    esac
}

# The code blocks of the section "Install", with a line `---` after each. Of the ways to install, only the commands
# with `curl` are run from here. `cargo install` and `brew install` would fetch what is released, not what is to be
# tried. So archives.yml installs the package and the formula itself, and walks only the steps after that.
blocks() {
    awk '
        /^## / { is_install = ($0 == "## Install") }
        !is_install { next }
        !is_code && /^ *```sh$/ { is_code = 1; next }
        is_code && /^ *```$/ { is_code = 0; print "---"; next }
        is_code { sub(/^   /, ""); print }
    ' "$readme"
}

if [ "$how" = archive ]; then
    [ -n "${CI:-}" ] || fail "this replaces /usr/local/bin/buddy. On a machine where that does no harm, set CI=1"
    what=$(cd "$what" && pwd)
    case $(uname -s) in
        Darwin) system=apple-darwin ;;
        Linux) system=unknown-linux-musl ;;
        *) fail "no archive for $(uname -s)" ;;
    esac
    # A folder can hold those of several targets. All are of one version.
    version=$(cd "$what" && ls buddy-*.tar.gz | sed -n '1s/^buddy-\([0-9.]*\)-.*/\1/p')
    [ -n "$version" ] || fail "no archive in $what"
    blocks | awk -v name="$system" '
        $0 == "---" { if (index(block, "curl ") && index(block, name)) printf "%s", block; block = ""; next }
        { block = block $0 "\n" }
    ' | sed "s/^version=.*/version=$version/" > "$work/install"
    [ -s "$work/install" ] || fail "the README has no commands for $system"

    # Where release.yml puts the files.
    repository=$(sed -n 's/^repository = "\(.*\)"$/\1/p' "$(dirname "$readme")/Cargo.toml")
    cat > "$work/stand-ins/curl" << END
#!/bin/sh
for url in "\$@"; do :; done
file=\${url##*/}
if [ "\$url" != "$repository/releases/download/v$version/\$file" ]; then
    echo "FAILED: a release has nothing at \$url" >&2
    exit 1
fi
cp "$what/\$file" .
END
    # A container has no sudo, and needs none.
    # shellcheck disable=SC2016
    command -v sudo > /dev/null || printf '#!/bin/sh\nexec "$@"\n' > "$work/stand-ins/sudo"
    chmod +x "$work/stand-ins/"*
    echo "== The commands of the README for $system"
    cat "$work/install"
    (cd "$work/downloads" && PATH="$work/stand-ins:$PATH" sh -eu "$work/install")
    buddy=/usr/local/bin/buddy
else
    [ "$how" = program ] || fail "unknown way: $how"
    buddy=$(cd "$(dirname "$what")" && pwd)/$(basename "$what")
fi
[ -x "$buddy" ] || fail "$buddy is not there"

# Nothing of the machine but the system's own programs, and no settings of whoever runs this.
clean() {
    env -i HOME="$work/home" PATH="$(dirname "$buddy"):/usr/bin:/bin" "$@"
}

echo "== The steps of the README"
said=$(clean buddy --version)
[ "$how" = program ] || [ "$said" = "buddy $version" ] || fail "$said is not $version"
blocks | grep '^buddy ' > "$work/steps" || fail "the README has no steps"
for step in "buddy connect claude" "buddy connect codex" "buddy connect copilot" "buddy connect qwen" \
    "buddy connect codebuddy" "buddy connect workbuddy" "buddy connect qwenwork" "buddy connect hermes" \
    "buddy watch" "buddy hatch"; do
    grep -q "^$step" "$work/steps" || fail "the README has no step $step any more, so change this script"
done
while read -r step; do
    case $step in
        "buddy connect "*) step="$step --yes" ;;
    esac
    echo "\$ $step"
    # Without a terminal, `buddy watch` writes one line and ends.
    clean sh -c "$step" < /dev/null || fail "$step"
done < "$work/steps"
for agent in claude codex copilot qwen codebuddy workbuddy qwenwork hermes; do
    holds "$(clean buddy connect $agent < /dev/null)" "already connected"
done
# The bar that shows whether the terminal has 24-bit color. Here, only that the command writes such colors.
blocks | grep '^awk ' > "$work/color" || fail "the README has no color test any more, so change this script"
holds "$(clean sh "$work/color")" "[48;2;"
name=$(sed -n 's/^buddy hatch \([^ ]*\).*/\1/p' "$work/steps" | head -n 1)
said=$(clean buddy status)
holds "$said" "$name the "
holds "$said" "Level 1"
# The README says that this can be done only once.
holds "$(clean buddy hatch Another --species ember)" "$name the "
[ "$(clean buddy status)" = "$said" ] || fail "a second hatch changed something"

echo "== A dragon and one session"
rm -rf "$work/home"
mkdir "$work/home"
holds "$(clean buddy hatch Long --species dragon)" "Long the dragon has hatched."
clean buddy connect claude --yes > /dev/null
settings=$work/home/.claude/settings.json
grep -q "hook claude" "$settings" || fail "no hook in $settings"

# happens EVENT [MORE FIELDS]: the hook as Claude Code calls it.
happens() {
    printf '{"session_id":"one","transcript_path":"/none","cwd":"/work/shop","hook_event_name":"%s"%s}' "$1" "${2:-}" |
        clean buddy hook claude
}
holds "$(clean buddy line)" "nothing waiting"
happens UserPromptSubmit ',"prompt":"made up"'
holds "$(clean buddy line)" "1 working"
happens Notification ',"notification_type":"permission_prompt","message":"made up"'
holds "$(clean buddy line)" "1 waiting"
holds "$(clean buddy watch)" "waiting for you"
happens Stop
holds "$(clean buddy line)" "1 finished"
holds "$(clean buddy watch)" "shop"
holds "$(clean buddy status)" "Long the dragon"
# It goes on until nobody reads any more.
holds "$(clean buddy frames | head -n 1)" '"type":"frame"'
holds "$(clean buddy open)" "finished"
holds "$(clean buddy line)" "nothing waiting"

echo "All steps work with $(clean buddy --version) on $(uname -sm)"
