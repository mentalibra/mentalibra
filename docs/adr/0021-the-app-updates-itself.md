# 0021 – The app updates itself with releases that the project has signed

- Status: accepted
- Date: 2026-12-26

## Context

Whoever uses Mentalibra had to download every version by hand, nightlies every day. A family will not do that, and an app that keeps its data on the device has to receive repairs quickly. There is no app store that could take care of it, and none is planned as the only way (ADR 0007).

The updater of Tauri cannot install anything on Android. The APK of a nightly is signed with a public test key (ADR 0008), and the Windows installer is not signed at all, so neither proves where a package comes from.

## Decision

- **One own updater for both systems** in `crates/update`. It looks at the releases on GitHub once a day, sends nothing but the request, and stays within its channel: a nightly never becomes a stable version or the other way round.
- **A signed file tells what a release consists of**: version, channel, and size and SHA-256 of every package. It travels in one file with its signature, so the two never come from different releases. The release pipeline signs it with a minisign key that exists only as a secret on GitHub and with the maintainer. The public key is built into the app. The app reads the file only after its signature, installs a package only if it is the one named there, and checks both again right before installing.
- **Never backwards.** The app takes only versions above the running one and above the highest one it has seen.
- **Automatic unless switched off.** A phone downloads by itself only on networks that cost nothing. It installs while nobody uses the app. On Windows an update is installed at the next start, before a household is opened, and never while Mentalibra is open twice.
- **Android asks where it has to.** From Android 12 on an app may update itself silently once somebody has allowed it to install apps. Before that, a notification leads to the question of the system. Each version is announced once: before it needs somebody, before the next start on Windows, or after it was installed silently. An installation that failed is not repeated by itself.
- **Independent of the household.** The updater needs no PIN, no key store and no household, runs in a job of its own, and is offered on the pages for unlocking and for storage problems. It may be what repairs the app.
- **The pipeline opens households of earlier versions** before it builds anything. If that fails, there is no release.
- **A nightly replaces the last one only when it is complete.**

## Consequences

- Repairs reach every device within about a day, and so do mistakes. The test with earlier households has to grow with every change of the format on the disk.
- The signing key becomes the most valuable secret of the project. See [release signing](../release-signing.md) for how it is kept and what happens if it is lost.
- Somebody who blocks the connection can hold back updates, but not swap them. After a week without an answer the app mentions it. Whoever controls the release page can also keep serving the newest file that a device already knows, and nobody notices. Only a date that is signed again and again would show that.
- Somebody may open the app in the very seconds in which Android replaces it. Then it closes once. Files are replaced in one piece, so the household stays intact.
- An installer on Windows that breaks off while it copies can leave an app that does not start. Installing it by hand repairs it, and the household stays.
- Apps that somebody builds from the source do not update themselves.
- Android needs the permission to install packages. The app uses it for itself only. Builds without the updater ask for it too, so a store such as F-Droid needs a variant without it.
- Nightly and stable still share one installation on Windows, unlike on Android. The updater does not mix them, but installing both by hand does.
- From 2027 on Android will only install apps of registered developers without detours. That does not change this decision, but it needs an account.
