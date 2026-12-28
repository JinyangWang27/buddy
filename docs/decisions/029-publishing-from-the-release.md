# 029 — Publishing from the release

**Status** Accepted. Extends [decision 019](019-archives-for-each-release.md) and [026](026-npm-package.md), and replaces the step by hand of [015](015-release-please.md).

After each release, the owner had to run `cargo publish` and `npm publish` by hand. That is easily forgotten, and until then `cargo install buddy-cli` and `npx buddy-pet` install the version before.

## Decision

**Once a release has all its files, `release.yml` publishes it to crates.io and npm.** So merging the release pull request is the last yes.

- **No token is kept.** Both registries know the repository, the workflow and its environment, and give a run a token that ends soon. Both call this Trusted Publishing.
- **It publishes what was tried.** npm gets the very file of the release. crates.io gets the package from the tag, which `archives.yml` has built and installed before.
- **A version that is there already is left alone,** and the run stays green. So a run can be repeated, and publishing by hand still works. Only if npm has another package under the version of the release does the run fail, because the sums in that package fit no file.
- **Only the newest release is published.** The workflow can be run by hand for an older one, and then npm would offer that as the latest. An older one that crates.io lacks goes there by hand, with `cargo publish` from its tag.
- **The jobs that publish run nothing that was built,** and no code of a dependency. Whatever runs there could publish too.

Each registry is one job after `complete`, and knows nothing of the other. If one fails, the other still publishes. A third would be one more job.

## Set up once

The owner does this, on three sites. The names have to be exactly these.

1. **GitHub**, in the settings of the repository, under Environments: a new environment `release`. Under "Deployment branches and tags", choose "Selected branches and tags" and add `main`. Then a changed workflow on another branch cannot publish. If this step is left out, GitHub makes the environment itself, without that limit.
2. **crates.io**, in the settings of `buddy-cli`, under Trusted Publishing, "Add":

   | Field | Value |
   | --- | --- |
   | Publisher | GitHub |
   | Repository owner | `JinyangWang27` |
   | Repository name | `buddy` |
   | Workflow filename | `release.yml` |
   | Environment name | `release` |

3. **npm**, in the settings of `buddy-pet`, under Trusted Publisher, GitHub Actions. **Do this at most two days before a release:** npm drops a new entry that has published nothing by then. After its first package, it stays.

   | Field | Value |
   | --- | --- |
   | Organization or user | `JinyangWang27` |
   | Repository | `buddy` |
   | Workflow filename | `release.yml` |
   | Environment name | `release` |
   | Allowed actions | Also `npm publish`. Without it, npm takes a package only to hold it for approval, and the job fails. |

## If something was not published

The run is red, and the release itself is complete. Mend the cause, such as an entry that is missing or that npm has dropped. Then "Re-run failed jobs" on the page of the run, or start it by hand as [decision 019](019-archives-for-each-release.md#if-a-release-has-no-archives) says. Do not take "Re-run all jobs": that finds no new release, publishes nothing and is green. So is the next push to `main`, which looks only for the files of the release. A registry can take a few minutes to show a new version, so do not repeat a run right after something was published.

By hand it still goes as well: `cargo publish` from the tag, and for npm [these commands](../../npm/README.md#by-hand).

## What was not chosen

- **A person who approves each run,** as an environment can ask for. The merge is that approval already. And a run that waits holds back all later ones, so release-please would not update its pull request meanwhile. Whoever wants it adds "Required reviewers" to the environment, and nothing here changes.
- **npm's staged publishing,** which holds each package until the owner approves it on npm. It is one more step by hand after each release, for one of two registries.
- **A workflow of its own that starts with a release.** [GitHub starts none](019-archives-for-each-release.md#alternatives) for a release that a workflow made.
- **Homebrew too.** [The tap is another repository](../../packaging/homebrew/README.md#by-itself), which needs a token that is kept.

## Consequences

- A version on crates.io or npm can never be replaced. So look at the release pull request [as before](019-archives-for-each-release.md#a-release-step-by-step), and do not merge it on trial.
- `release.yml` cannot be renamed without a change on both sites.
- npm shows for each version which run published it, and the commit of that run. That record is public, like the repository.
- The tokens and the upload cannot be tried without publishing. A version that only one registry lacks is a trial for that one, by a run by hand. Otherwise, the next release is the first trial.
- One more action of others, that of the Rust project which asks crates.io for the token. It is pinned to a commit.
