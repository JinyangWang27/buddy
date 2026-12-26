# 019 — Archives of the program for each release

**Status** Accepted. Extends [decision 015](015-release-please.md).

Until now the only way to install Buddy was `cargo install buddy-cli`, which needs Rust. Most people who run coding agents do not have it.

## Decision

**When release-please has made a release, the same workflow builds the program for four targets and adds the archives to that release.** Everything else of decision 015 stays: the owner merges the release pull request, and nothing publishes to crates.io by itself.

| Target | For |
| --- | --- |
| `aarch64-apple-darwin` | Macs with Apple silicon |
| `x86_64-apple-darwin` | Macs with an Intel processor |
| `x86_64-unknown-linux-musl` | Linux on x86-64 |
| `aarch64-unknown-linux-musl` | Linux on 64-bit ARM |

Each `buddy-<version>-<target>.tar.gz` holds one folder of the same name with the program, the license and the README. Beside it lies `buddy-<version>-<target>.tar.gz.sha256`, as `shasum -a 256` writes it. There is none for Windows, which is [not supported yet](../../README.md#platforms).

**On Linux it is musl, linked into the program.** Buddy uses no library of the system: it is Rust throughout, it starts `git` and the programs of the terminals as commands, and it reads the time zone from the system's files. So one program runs on every distribution. One that is linked to glibc would run only where glibc is as new as on the machine that built it.

**The program is built from the package,** the same files that crates.io gets.

## Who may do what

The workflow is [`release.yml`](../../.github/workflows/release.yml), which calls [`archives.yml`](../../.github/workflows/archives.yml).

| Job | Permissions |
| --- | --- |
| `release-please` | Write to the repository, issues and pull requests, as before |
| `archives`, which builds and installs | Read the repository. A build runs code of every dependency. |
| `attach`, which adds the archives to the release | Write to the repository. It checks the sums and runs nothing that was built. |

There is no other secret than the token that GitHub gives each run, and none for crates.io. A pull request, also one from a fork, runs only `archives.yml`. It builds and installs the same way and can write nothing. The archives stay with the run for 7 days.

## What is checked before the archives are added

[`tests/first_steps.sh`](../../tests/first_steps.sh) takes the commands of the [install section](../../README.md#install) out of the README and runs them: each archive on a machine of its kind, on Linux in a bare Debian. Then it connects both agents in a home of its own, hatches a Buddy and plays one session to it. If a step does not work as written, nothing is added to the release. The package is installed in the same way, with the oldest Rust that the README allows.

## Consequences

- **For about five minutes a release has no archives yet.** If a job fails, it stays without them until the job is run again from the page of the run. The release itself and its tag are there already.
- **The program is not notarized by Apple,** which needs a paid account and a secret. `curl` and Homebrew do not mark a download as quarantined, and a browser does.
- **Two more actions of others,** those of GitHub that hand files from one job to another. They are pinned to commits.
- **The version in the README's commands** is raised by release-please too, between the marks `x-release-please-start-version` and `x-release-please-end`.

## Alternatives

- **An install script** for `curl … | sh`. Not wanted yet. The commands in the README do the same and can be read.
- **A tool such as cargo-dist** writes such a workflow, with installers for more systems. It would be one more thing to trust and to update, for four builds.
- **A workflow that starts when a release is published.** GitHub starts none for a release that the token of a workflow made.
- **Homebrew's own core.** It builds from source and asks for a project that is known already. [A tap](../../packaging/homebrew/README.md) needs neither.
