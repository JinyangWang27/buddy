# 031 — Signing the desktop pet for macOS

**Status** Accepted. Replaces what [decision 025](025-downloads-of-the-desktop-pet.md#nothing-is-signed) says about macOS. The first signed release is 0.6.0.

Up to 0.5.0, `Buddy.app` was signed for itself only. After a download with a browser, macOS refused to open it, and the way around that is in the System Settings.

## Decision

**A release has `Buddy.app` signed with the owner's Developer ID, notarized by Apple, and with Apple's ticket in it.** macOS then asks once whether to open an app from the internet, and opens it. With the ticket, it needs no network for that.

- **A job of its own signs the app that was built.** A build runs code of all dependencies, and the certificate must not be beside that. The job `sign` in [`desktop-archives.yml`](../../.github/workflows/desktop-archives.yml) takes the archive, runs [`sign.sh`](../../packaging/macos/sign.sh) with nothing but tools of macOS and Xcode, and puts the signed archive in the place of the other. It never starts the app. Before it signs, it writes the sums of the archives of `buddy` into the app, so that [an update by a click](034-updates-on-a-click.md) can trust that one too. Everything after it gets the signed one: the install on both kinds of Mac, the npm package with its sums, and the release.
- **The secrets are in an environment `signing`, which lets only `main` in.** It is not the environment `release`: whatever runs [there](029-publishing-from-the-release.md) could publish.
- **Pull requests and forks sign nothing** and stay green. Their app is signed for itself only, as before. What they do try is the script, with certificates that are made on the spot and [stand-ins for Apple's service](../../packaging/macos/tests/sign.sh).
- **A release is never unsigned by accident.** If a secret is missing, the certificate has expired or Apple refuses the app, the run fails and says why, and the release gets none of its files, not even the program. A quiet way back to an unsigned app would be found by the first person who downloads it. So **the secrets have to be there before the next release.**
- **One entitlement,** `com.apple.security.automation.apple-events`. With it and a text in its `Info.plist`, macOS asks the user whether Buddy may control Terminal, which [the jump to a tab there](../agent-integration.md#terminal-and-iterm2) needs. `sign.sh` gives it to the app again, from [the same file](../../desktop/src-tauri/Entitlements.plist) as the build, because a new signature drops it. `osascript` of the system sends the events. On a virtual Mac, an app signed for itself was allowed to use it without the entitlement too, but Apple documents the entitlement for every app with the hardened runtime. The app has had the hardened runtime, which Apple asks for, since its first release, because Tauri turns it on. With it, CI opens the app, which draws with the WebKit of the system and starts `buddy`. The code in its pages is compiled in a process of the system and not in the app. It needs no other one.

**The signature names its owner.** Everyone who has the app can read the name of the Apple developer account and its team ID in it.

## Set up once

This takes a paid membership in the Apple Developer Program. Nothing of this belongs into a file of the repository, an issue or a chat.

1. **The certificate.** Only the Account Holder can make it. In Xcode, it is Settings, Accounts, "Manage Certificates…", then `+` and "Developer ID Application". Without Xcode, [Apple says how](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/). If it asks for an intermediary, take "G2 Sub-CA". An older certificate works only if its issuer in Keychain Access says G2: [those of the one before end on 2027-02-01](https://developer.apple.com/help/account/certificates/replace-developer-id-certificates/). "Apple Development", "Apple Distribution" and "Developer ID Installer" are other kinds and do not work.
2. **Its file.** In Xcode, a right click on that line has "Export Certificate". Or in Keychain Access, under "login" and "My Certificates", select only the line "Developer ID Application: …". Choose File, "Export Items…" and the format `.p12`. Give it a password.
3. **The key for Apple's service.** In [App Store Connect](https://appstoreconnect.apple.com), open Users and Access, Integrations, App Store Connect API. The first time, the Account Holder has to request access there, and Apple [looks at each request](https://developer.apple.com/help/app-store-connect/get-started/app-store-connect-api/), so it can take a while. Under "Team Keys", make one with the access "Developer". An individual key does not work here. The `.p8` file can be downloaded only once. The page also shows the Issuer ID, above the list, and the Key ID.
4. **GitHub**, in the settings of the repository, under Environments: a new environment `signing`. Under "Deployment branches and tags", choose "Selected branches and tags" and add `main`. Add these as **environment secrets**. As repository secrets, every workflow of a branch here could read them.

   | Secret | Value |
   | --- | --- |
   | `APPLE_CERTIFICATE` | The `.p12` file in Base64 |
   | `APPLE_CERTIFICATE_PASSWORD` | The password of that file |
   | `APPLE_API_ISSUER` | The Issuer ID |
   | `APPLE_API_KEY` | The Key ID |
   | `APPLE_API_KEY_P8` | The whole text of the `.p8` file |

   With `gh`, once the environment is there. The two files do not pass through the clipboard then, and it asks for the other three:

   ```sh
   base64 -i certificate.p12 | gh secret set APPLE_CERTIFICATE --env signing --repo JinyangWang27/buddy
   gh secret set APPLE_API_KEY_P8 --env signing --repo JinyangWang27/buddy < AuthKey_XXXXXXXXXX.p8
   gh secret set APPLE_CERTIFICATE_PASSWORD --env signing --repo JinyangWang27/buddy
   gh secret set APPLE_API_ISSUER --env signing --repo JinyangWang27/buddy
   gh secret set APPLE_API_KEY --env signing --repo JinyangWang27/buddy
   ```

5. **Try it**, as below. Then delete the two files, or keep them in a password manager. The certificate stays in the keychain of that Mac, and a new `.p8` can be made at any time.

## Try it without a release

```sh
gh workflow run archives.yml --ref main
```

On GitHub, that is Actions, Archives, "Run workflow". On `main`, it builds, signs and notarizes the app as a release does, installs it on both kinds of Mac and asks their Gatekeeper. It attaches and publishes nothing. The signed app is in the artifact `archive-desktop-universal-apple-darwin` of the run for 7 days. Download that with a browser and open it, which no workflow can try.

**Do this before the first release with it.** Apple usually answers within 15 minutes, but developers report that the first apps of a new account took it many hours, and some days. The job waits for an hour and then fails. In that case, run it again the next day, and leave the release pull request alone until one run is green.

## If the signing fails

The release is there, without files. Mend the cause, then "Re-run failed jobs" on the page of the run, or start it by hand as [decision 019](019-archives-for-each-release.md#if-a-release-has-no-archives) says. If Apple refused the app, its reasons are in the log of the job.

| What | What to do |
| --- | --- |
| The certificate expires, [each year](https://developer.apple.com/news?id=w4atic4c). The log of each signing has the date. | From then on, releases fail. Apps that are out go on working, because the signature has Apple's time stamp. Make a new certificate, steps 1 and 2, and replace the first two secrets. |
| The certificate or its file leaked | Delete the secrets, make a new certificate and a release with it. Then ask Apple to revoke the old one, by a mail to `product-security@apple.com`. **After that, [every app signed with it stops working](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/),** so its users need the new release first. |
| The `.p8` file leaked | Revoke the key in App Store Connect at once and make a new one, step 3. Apps that are out do not need it. |

## What was not chosen

- **Tauri's own signing,** which reads such variables during the build. The certificate would then lie in a job that runs the code of all dependencies, and the Tauri CLI from npm.
- **A release that goes on unsigned with a warning.** Nobody reads the warning of a green run. And its files stay, because others rely on their sums.
- **An action of others for the certificate or for notarizing.** It would see the secrets. Apple's tools take a few lines.
- **A disk image.** The archive can hold the ticket as well, because it is in the app. [Decision 025](025-downloads-of-the-desktop-pet.md#what-was-not-chosen) has the rest.

## Consequences

- **A release needs Apple's service,** and takes some minutes longer. While that is down, so are releases.
- **The certificate has to stay with the same team.** Each app [updates itself](034-updates-on-a-click.md) only to one of the team that signed it.
- **The certificate vouches for what the build made.** A dependency that turns bad would be signed too. The separate job keeps it from the certificate, not from the app.
- **The program `buddy` is not signed** and not notarized, as before. `npx`, `curl` and Homebrew set no mark, so only a download with a browser is refused. The app does not change that, because it starts the `buddy` that is there. A ticket cannot be put into a plain program, so macOS would ask Apple's servers for it.
- **Windows is as before.**
- The first run on `main` with the secrets is the first real trial of the certificate, of Apple's answer and of the ticket.
