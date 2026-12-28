# 015 — Releases prepared by release-please

**Status** Accepted. [Decision 019](019-archives-for-each-release.md) adds archives of the program to each release, and [025](025-downloads-of-the-desktop-pet.md) those of the desktop pet.

Versions after 0.1.0 are not raised by hand. After each merge to `main`, [release-please](https://github.com/googleapis/release-please) opens or updates one pull request that raises the version in `Cargo.toml` and `Cargo.lock` and adds a section to the [changelog](../../CHANGELOG.md). Merging that pull request creates the tag and the release on GitHub. The workflow is [`release.yml`](../../.github/workflows/release.yml), its settings are `release-please-config.json`, and `.release-please-manifest.json` holds the last released version. A change to [`desktop/`](../../desktop/README.md) alone raises it too, because a release holds the pet on the desktop. Its own version, in `desktop/Cargo.toml` and `desktop/Cargo.lock`, is raised along.

## What it asks of a change

The title of a pull request becomes the subject of its commit on `main`, and release-please reads only subjects that follow [Conventional Commits](https://www.conventionalcommits.org/):

| Prefix | Effect while the version is below 1.0 |
| --- | --- |
| `fix:` | The patch number rises, and the change is listed under "Bug Fixes". |
| `feat:` | The minor number rises, and the change is listed under "Features". |
| `feat!:` or `fix!:` | Something a user relied on changes. The minor number rises. |
| `docs:`, `test:`, `ci:`, `refactor:`, `chore:` | No release, and no line in the changelog. |

A subject without a prefix is ignored, as every subject before this decision is.

## Consequences

- **The changelog is generated** from those subjects, one line for each change. The entry for 0.1.0 was written by hand and stays as it is. A line can be reworded in the release pull request before it is merged, but the next merge to `main` writes the section anew.
- **CI does not run on the release pull request.** GitHub starts no workflow by itself for a pull request that its own token opened. The runs wait for ["Approve and run"](019-archives-for-each-release.md#consequences). That pull request changes only the version and the changelog, and CI has run on every commit it lists. Closing and reopening it by hand starts CI.
- **The workflow uses an action of others,** which [CI](../../.github/workflows/ci.yml) avoids. It is pinned to a commit, because the job may write to the repository.
- **The repository lets workflows open pull requests,** a setting of GitHub that is off by default.
- **Publishing stays a step by hand.** Nothing in the workflow publishes to crates.io. After the release pull request is merged, `cargo publish` is run from the tag. crates.io can take a release from a workflow without a stored token (Trusted Publishing), but not the first release of a crate. That step can be added once 0.1.0 is published.
- **0.1.0 is the starting point.** release-please counts from the tag `v0.1.0`. Until that tag exists, the workflow prepares nothing.
