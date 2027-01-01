# 019 — Archives of the program for each release

**Status** Accepted. Extends [decision 015](015-release-please.md), and is extended by [025](025-downloads-of-the-desktop-pet.md): since 0.3.0, a release also has the desktop pet, and the program for Windows on trial. [Decision 029](029-publishing-from-the-release.md) publishes it to crates.io and npm. Since 2027-01-01, [fewer pull requests build them](#which-pull-requests-build-them). The numbers of files here are those of 0.2.0.

Until now the only way to install Buddy was `cargo install buddy-cli`, which needs Rust. Most people who run coding agents do not have it.

## Decision

**When release-please has made a release, the same workflow builds the program for four targets and adds the archives to that release.** Everything else of decision 015 stays: the owner merges the release pull request.

| Target | For |
| --- | --- |
| `aarch64-apple-darwin` | Macs with Apple silicon |
| `x86_64-apple-darwin` | Macs with an Intel processor |
| `x86_64-unknown-linux-musl` | Linux on x86-64 |
| `aarch64-unknown-linux-musl` | Linux on 64-bit ARM |

Each `buddy-<version>-<target>.tar.gz` holds one folder of the same name with the program, the license and the README. Beside it lies `buddy-<version>-<target>.tar.gz.sha256`, as `shasum -a 256` writes it. Until 0.3.0 there was none for Windows, which is [not supported yet](../../README.md#platforms).

**On Linux it is musl, linked into the program.** Buddy uses no library of the system: it is Rust throughout, it starts `git` and the programs of the terminals as commands, and it reads the time zone from the system's files. So one program runs on every distribution. One that is linked to glibc would run only where glibc is as new as on the machine that built it.

**The program is built from the package,** the same files that crates.io gets.

## Who may do what

The workflow is [`release.yml`](../../.github/workflows/release.yml), which calls [`archives.yml`](../../.github/workflows/archives.yml).

| Job | Permissions |
| --- | --- |
| `release-please` | Write to the repository, issues and pull requests, as before |
| `archives`, which builds and installs | Read the repository. A build runs code of every dependency. |
| `sign`, part of `archives`, which [signs the pet for macOS](031-signing-the-desktop-pet-for-macos.md) | Read the repository, and the certificate in the environment `signing`. It runs nothing that was built. |
| `attach`, which adds the archives to the release | Write to the repository. It takes exactly the files of [the list](../../packaging/release-files.txt), each archive with its own sum, and runs nothing that was built. |
| `complete`, which fails if the release lacks one of them | Read the repository |
| `crates` and `npm`, which [publish](029-publishing-from-the-release.md) | Ask for a token of their registry. They run nothing that was built. |

Besides the token that GitHub gives each run, only `sign` has secrets. There is none for crates.io. A pull request, also one from a fork, runs only `archives.yml`. It builds and installs the same way and can write nothing. The archives stay with the run for 7 days.

## What is checked before the archives are added

[`tests/first_steps.sh`](../../tests/first_steps.sh) takes the commands of the [install section](../../README.md#install) out of the README and runs them: each archive on a machine of its kind, on Linux in a bare Debian. Then it connects each agent in a home of its own, hatches a Buddy and plays one session to it. If a step does not work as written, nothing is added to the release. The package is installed in the same way, with the oldest Rust that the README allows.

## Which pull requests build them

**Only those that touch what makes, holds or installs the archives:** the three workflows, `packaging/`, `npm/`, the `Cargo` files, the settings and icons of the app, and the scripts that install. Until 2027-01-01, every change to `src/`, `desktop/` or the README built them too.

That was 30 of the 38 jobs of such a push, 12 of them on a Mac, and GitHub gives an account five Macs at a time. So on a busy day, pull requests waited for each other. In 195 runs for pull requests, a fault of Buddy was found twice, each time in a pull request that was adding archives.

What a change to the code or the README could break is looked for elsewhere:

| What | Where |
| --- | --- |
| The steps of the README after the install | `tests/first_steps.sh` in [`ci.yml`](../../.github/workflows/ci.yml), on Linux |
| The package, which lacks everything outside `src/` that the code could need, with the oldest Rust | In `ci.yml`, on Linux and with the locked dependencies. The newest ones, macOS and the install itself are tried on the release pull request. |
| What the npm package repeats from the code and from `desktop/README.md` | `npm/tests/parts.test.js` in `ci.yml` |
| The pet on each system | [`desktop.yml`](../../.github/workflows/desktop.yml), with the app for macOS in debug |
| The archives themselves, the install commands of both READMEs, npm and Homebrew | On the release pull request, which changes the `Cargo` files |

**The price:** a fault in the last row shows up at the release, with all changes since the one before. For a change to the code, the runs of [step 1 below](#a-release-step-by-step) are the first that try the archives. **So never merge the release pull request before its run of "Archives" is green.** If nobody approves that run, the first trial comes when the tag is there already.

To try them earlier, start the workflow by hand, with a branch: `gh workflow run archives.yml --ref your-branch`. That needs the right to write to the repository, so in a fork, run it there. With `--ref main`, it also [signs the app with the real certificate](031-signing-the-desktop-pet-for-macos.md) and waits for Apple.

## Consequences

- **For about a quarter of an hour a release has no archives yet.** The release itself and its tag are there already.
- **If the archives are missing,** the workflow fails, and so does every later run on `main` until the newest release is complete. There are [two ways back](#if-a-release-has-no-archives).
- **CI does not start by itself on the release pull request,** as decision 015 says. The new version in the README's commands would first be tried when the release is there already. GitHub does create the runs and holds them back until somebody who may write presses "Approve and run" on that pull request. That needs no token, and tries everything but the attaching. Every push to `main` renews the pull request, so do it right before the merge.
- **The program is not notarized by Apple,** which needs a paid account and a secret. `curl` and Homebrew do not mark a download as quarantined, and a browser does.
- **Two more actions of others,** those of GitHub that hand files from one job to another. They are pinned to commits.
- **The version in the README's commands** is raised by release-please too, between the marks `x-release-please-start-version` and `x-release-please-end`.

## A release, step by step

1. **Look at the release pull request.** In its README and in `desktop/README.md`, the version between the marks `x-release-please-start-version` and `x-release-please-end` has to be the new one in every block, and nothing else in them may have changed. `desktop/Cargo.toml` and `desktop/Cargo.lock` have it too. Outside those marks, no line of a page may be gone: until the run of "Release" for the last merge to `main` is green, the pull request [can hold an older copy](015-release-please.md#consequences). Approve the runs that wait there, and wait for them.
2. **The owner merges it.** The workflow makes the tag and the release, and adds the archives.
3. **Wait until the run of "Release" is green,** and see that the release has twenty files besides the source: nine archives, the npm package, and their sums. Then [crates.io and npm have it too](029-publishing-from-the-release.md).
4. **Try the npm package:** `npx buddy-pet@latest --version` prints the new version, a few minutes after the run.
5. **[Update the Homebrew tap](../../packaging/homebrew/README.md#after-each-release).**

**At the first release, 0.2.0 on 2026-12-26,** every job was green the first time, and the eight files were attached with the right sums. The way by hand, below, was first used for 0.3.0 on 2026-12-28, to [publish it to crates.io](029-publishing-from-the-release.md). It built and checked everything, and changed none of the files, because the release had them all.

## If a release has no archives

- **On the page of the run, "Re-run failed jobs"**, for a fault that passes, such as a download that failed. Do not take "Re-run all jobs": then release-please runs again, finds nothing to release, and nothing is built. What was built is kept for 7 days. After that, only the other way is left.
- **By hand, at any time:** `gh workflow run release.yml --ref main -f tag=v0.3.0` with the tag of the release, or on GitHub under Actions, Release, "Run workflow". It builds from that tag, checks as usual and adds the files. A release up to 0.2.0 needs its own workflow, so `--ref v0.2.0` for that one. If the release has all of them already, none is changed, because others may rely on their sums. If one is missing, all are replaced by those of the new build. The Homebrew formula and the npm package hold the sums, so those come only once a release is complete.

If the fault is in the tag itself, neither helps. Then mend it on `main` and make the next release.

If the job "Sign the app for macOS" failed, first mend the cause as [decision 031](031-signing-the-desktop-pet-for-macos.md#if-the-signing-fails) says. Then either way above works.

## Alternatives

- **An install script** for `curl … | sh`. Not wanted yet. The commands in the README do the same and can be read.
- **A tool such as cargo-dist** writes such a workflow, with installers for more systems. It would be one more thing to trust and to update, for four builds.
- **A workflow that starts when a release is published.** GitHub starts none for a release that the token of a workflow made.
- **Homebrew's own core.** It builds from source and asks for a project that is known already. [A tap](../../packaging/homebrew/README.md) needs neither.
