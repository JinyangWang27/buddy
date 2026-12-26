# The Homebrew formula

`buddy.rb.in` is the formula for a tap, with places for the version and the sums. `formula.sh` fills them in. This folder is not part of the crate, because only `src/`, the README and the license are.

**The tap does not exist yet.** It is to be the public repository `JinyangWang27/homebrew-buddy`, with the formula as `Formula/buddy.rb`. Homebrew leaves out the `homebrew-`, so the command is `brew install JinyangWang27/buddy/buddy`: owner, tap, formula.

## After each release

Wait until the run of "Release" is green, so that the release has its archives, then run this in a checkout of this repository. The second line writes into a checkout of the tap beside it.

```sh
version=0.2.0
gh release download "v$version" --repo JinyangWang27/buddy --pattern '*.sha256' --dir "sums-$version"
sh packaging/homebrew/formula.sh "$version" "sums-$version" > ../homebrew-buddy/Formula/buddy.rb
```

Look at the difference, commit it in the tap and push it. `formula.sh` stops if one of the four sums is missing or is that of another archive. It writes to stdout, so run it again after an error: the file is empty then.

[CI](../../.github/workflows/archives.yml) fills in the formula with archives that it just built, and installs and tests it on macOS and Linux.

## By itself

Not built. The token of a workflow can write only to its own repository. A job after `attach` in `release.yml` would need another one: a fine-grained personal access token, or a deploy key, that may write only the contents of the tap. The owner would have to make it and add it as a secret here.

## For the README, once the tap exists

> **With [Homebrew](https://brew.sh)**, on macOS or Linux:
>
> ```sh
> brew install JinyangWang27/buddy/buddy
> ```

And in `docs/recovery.md`, `brew upgrade buddy` under "Update" and `brew uninstall buddy` under "Remove everything". On Linux, `buddy connect` has to run again after each upgrade, because the system resolves the link to the folder of one version. The formula says so too.
