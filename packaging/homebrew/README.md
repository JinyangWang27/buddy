# The Homebrew formula

`buddy.rb.in` is the formula for a tap, with places for the version and the sums. `formula.sh` fills them in. This folder is not part of the crate, because only `src/`, the README and the license are.

The tap is the public repository [`JinyangWang27/homebrew-buddy`](https://github.com/JinyangWang27/homebrew-buddy), with the formula as `Formula/buddy.rb`. Homebrew leaves out the `homebrew-`, so the command is `brew install JinyangWang27/buddy/buddy`: owner, tap, formula. Its first formula was for 0.2.0.

## After each release

1. **Wait until the run of "Release" is green.** Then the release has its archives.
2. **Write the formula.** Run this in a checkout of this repository, with the version of the release in the first line. The last line writes into a checkout of the tap beside it.

   ```sh
   version=X.Y.Z
   gh release download "v$version" --repo JinyangWang27/buddy --pattern '*.sha256' --dir "../sums-$version"
   sh packaging/homebrew/formula.sh "$version" "../sums-$version" > ../homebrew-buddy/Formula/buddy.rb
   ```

   `formula.sh` stops if one of the four sums is missing or is that of another archive. The file is empty then, so do not commit it.
3. **Look at the difference** in the tap. Only the version and the four sums should have changed. Commit and push it.
4. **Try it** on a machine with Homebrew:

   ```sh
   brew install JinyangWang27/buddy/buddy
   brew test JinyangWang27/buddy/buddy
   ```

   If you use a `buddy` from another install on that machine, take the trial away again, because Homebrew's may come first in the `PATH`: `brew uninstall buddy` and `brew untap JinyangWang27/buddy`.

This was done for 0.2.0 on 2026-12-26, on a Mac with Apple silicon.

[CI](../../.github/workflows/archives.yml) fills in the formula with archives that it just built, and installs and tests it on macOS and Linux.

## By itself

Not built. The token of a workflow can write only to its own repository. A job after `complete` in `release.yml`, like those for [crates.io and npm](../../docs/decisions/029-publishing-from-the-release.md), would need another one: a fine-grained personal access token, or a deploy key, that may write only the contents of the tap. The owner would have to make it and add it as a secret here.

## On Linux

`buddy connect` has to run again after each `brew upgrade buddy`, because the system resolves the link to the folder of one version. The formula says so after an install, and so do the [README](../../README.md#install) and [Recovery](../../docs/recovery.md#update).
