# Contributing

Choose a small outcome from the [roadmap](docs/roadmap.md). Describe how a user can verify it, which interfaces change and how failures behave.

Give the pull request a title that follows [Conventional Commits](https://www.conventionalcommits.org/), such as `fix: keep the pane of a session that moved`. It becomes the subject of the commit on `main`, and [the next version and the changelog are made from these subjects](docs/decisions/015-release-please.md): `fix:` for a fault that is mended, `feat:` for something new, and `docs:`, `test:`, `ci:`, `refactor:` or `chore:` for what a user does not notice. Add `!` before the colon if something a user relied on changes. Do not raise the version or add to the changelog yourself.

For documentation changes, check relative links, command spelling and consistency across the specs. Clearly distinguish planned behavior from released features.

Run the following for Rust changes.

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

One of the tests, `tests/architecture.rs`, reads `src/` and checks which module uses which. Every module belongs to a group, and [the table of the groups](docs/architecture.md#the-groups) says where a change goes and which groups a group may use. The test fails if a group uses one that it may not, if modules use each other in a circle, or if a new top-level module is in no group, and its message says what to do. It has no exceptions, so move the code or hand it what it needs from outside.

[CI](.github/workflows/ci.yml) runs these three on Linux, macOS and Windows for every pull request and every push to `main`, with the current stable Rust. The job for Windows may fail without failing the run, because [Windows is not supported yet](README.md#platforms). CI optimizes the tests a little, which makes the slowest ones several times faster. For a run of all tests, `CARGO_PROFILE_TEST_OPT_LEVEL=1 cargo test --all-features` does the same for you.

To see which lines the tests reach, install [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) with `cargo install cargo-llvm-cov --locked`. It runs the tests in a build of its own.

```sh
cargo llvm-cov --all-features         # a table in the terminal
cargo llvm-cov report --html --open   # the same run, line by line in the browser
```

CI measures it on Linux, prints the table and sends the result to [Codecov](https://codecov.io/gh/JinyangWang27/buddy). A program that a test starts with an empty environment is not counted. Neither is the desktop pet.

**The [desktop pet](desktop/README.md)** is a workspace of its own, which these commands leave out. For changes in `desktop/`, run [its checks](desktop/README.md#checks). [Its workflow](.github/workflows/desktop.yml) runs them too.

CI has no Rex, tmux or cmux, no Claude Code, no Codex, none of the other agents and no ccusage. The tests use stand-ins for them. The only real terminals there are Terminal on macOS, for `tests/front_app.sh`, and Windows Terminal, in the workflow of the desktop pet. If you try something in a real one, record it in [Tried live](docs/tried-live.md). A test that needs something only one system has carries a `cfg` for it. Of the checks for `claude-mod/` below, CI only runs the one of the recording and that of the shared rules, so run the others yourself.

The package is called `buddy-cli`, because `buddy` is taken on crates.io. The program stays `buddy`. If you change `Cargo.toml`, also run `cargo publish --dry-run`, which builds the package and uploads nothing, and look at `cargo package --list`. `rust-version` is the oldest Rust that was tried, so build with it before you lower it. The README names it too.

[Another workflow](.github/workflows/archives.yml) builds the archives of a release and installs them and the package on clean machines, with the oldest Rust. It runs for pull requests that touch what the archives are made or installed with, such as `packaging/`, `npm/`, a `Cargo.toml` or the settings of the app. A change to the code or to a README alone [comes to it with the release pull request](docs/decisions/019-archives-for-each-release.md#which-pull-requests-build-them). If yours could break an archive in another way, or changes the commands with `curl` in a README, start it by hand on your branch, in your fork if you have one: `gh workflow run archives.yml --ref your-branch`. `tests/first_steps.sh` takes the commands out of the README's section "Install", so a command that does not work as written fails there. CI walks the steps after the install for every pull request. Run `sh tests/first_steps.sh program target/debug/buddy` to try the steps after the install yourself. It uses a temporary home. The same workflow builds [the desktop pet](desktop/README.md) for each system and installs it with the commands of `desktop/README.md` and with [the npm package](npm/README.md). For changes to that one, run `node --test npm/tests/parts.test.js`. For macOS, it also tries [the signing of the pet](docs/decisions/031-signing-the-desktop-pet-for-macos.md) with stand-ins for Apple. What to do at a release, and if its archives are missing, is in [decision 019](docs/decisions/019-archives-for-each-release.md#a-release-step-by-step).

For changes to `claude-mod/`, run these with a current Claude Code. The tests take up to a minute and a half.

```sh
claude plugin validate claude-mod
claude plugin test claude-mod
```

Type-check it as well. Claude Code writes the types into `claude-mod/.claude-plugin/types/` when an interactive session loads the mod with `claude --plugin-dir claude-mod`. Git ignores them. Then run `npx -p typescript tsc -p claude-mod`.

The tests replay output of the real binary, `claude-mod/tests/recorded.ts`. It is made from the files described next, so after any change of these, write it anew and run the tests above. CI fails if you did not write it.

```sh
python3 claude-mod/tests/record.py > claude-mod/tests/recorded.ts
```

A few limits and rules exist in the mod and in the desktop pet, each with code of its own. [One file](tests/contract/README.md#what-the-programs-share) holds them together. This compares the mod with it, needs Node 22.6 or later, and runs in CI:

```sh
node --experimental-strip-types --test tests/mod_rules.test.mjs
```

The desktop pet and the mod are guarded by files. [`tests/contract/`](tests/contract/README.md) holds what the real binary says in the stream, in the answers of `buddy open` and `buddy notes --sessions`, and in `buddy status --json`, and `cargo test` fails if it says anything else. If you meant the change, write the files anew, look at the difference, run the tests of the pet's core, which read them, and write the recording of the mod as above.

```sh
BUDDY_WRITE_CONTRACT=1 cargo test --test contract
(cd desktop && cargo test -p buddy-desktop-core --locked)
```

Never add a pet you do not own to the repository, or anything made from it. Tests draw their own sprite sheets.

Use isolated fixtures for integration tests. Include a reproducible example for terminal changes. An [adapter for an agent](docs/decisions/022-one-file-per-agent.md) comes with a [recording of the real program](tests/payloads/README.md), which needs no account. Call out migrations, permission changes and any checks you could not run in the PR.

## The documentation site

[The site](https://jinyangwang27.github.io/buddy/) is made from the README, the guides in `docs/` and the pages of the desktop pet and the npm package. Nothing has to be written for it in English. [Decision 040](docs/decisions/040-a-site-of-the-docs.md) says what is on it and why. To look at it, with [uv](https://docs.astral.sh/uv/):

```sh
uv run docs/site/make.py build
python3 -m http.server -d target/site/html   # http://localhost:8000/buddy/
```

[Its workflow](.github/workflows/docs.yml) does the same for each pull request that touches these files, and publishes the site from `main`. It fails if a link leads nowhere, also after you renamed a heading.

**Do not write that something is in no release yet.** Nobody changes that sentence when the release comes. Say nothing, or name the last release without it, such as "after 0.7.0", which stays true.

**A change to an English page does not have to come with its translation.** The Chinese page then says at its top which sections are older, and CI warns. To bring one up to date, for example that of `docs/sync.md`:

1. `uv run docs/site/make.py pages` writes the English pages, as they are to be translated, into `target/site/pages/en/`.
2. Change `docs/zh/sync.md`, by [the rules and words](docs/site/glossary.md) for all pages.
3. `uv run docs/site/make.py translated sync` compares the two, and notes that the page is up to date.

For a change to `docs/site/make.py`, also run `python3 docs/site/test_make.py`.

## The contact sheet

After a change to how a species is drawn, look at every look in every pose. The command writes one PNG to the path you give, with an absolute path or one from the root of the repository. It checks nothing, so no other run of the tests includes it. Do not commit the picture.

```sh
BUDDY_CONTACT_SHEET=/tmp/contact-sheet.png cargo test --bin buddy contact_sheet -- --ignored
```

It shows each species in a row, with its infant, evolved and ascended look at eight times the size, awake, with open eyes, waving and napping, and all of them at their real size at the right end: first on a light background, then on a dark one. [What to look for](docs/evolution.md#the-size-of-the-pictures) is in the specification.

## What `buddy watch` writes

For a change to what `buddy watch` draws, measure the bytes per second again. The command takes half a minute, prints [the table of the effects](docs/evolution.md#what-they-cost) and checks nothing, so no other run of the tests includes it. It makes its own logs and pet in temporary folders, and needs macOS or Linux.

```sh
cargo test --release --test watch -- --ignored --nocapture what_the_effects_cost
```
