# 0008 – Nightly APKs with a public test key as a separate app

- Status: accepted
- Date: 2026-12-12

## Context

Testers need an installable Android build of the latest `main` on their phones without waiting for a stable release. The nightly shipped no APK as long as the release signing secrets were not configured, and CI artifacts are zipped debug builds (several hundred MB) that expire. Android only installs signed APKs, and updates only work when every build is signed with the same key.

## Decision

- The nightly APK is always signed with a **public test key** committed at `.github/android/nightly-test-key.p12` (alias `nightly-test`, password `mentalibra-nightly`). It is not a secret and gives no protection against tampering.
- Nightly builds use the application id `org.mentalibra.app.nightly` and the label "Mentalibra Nightly", so they install next to stable builds and the test key can never replace a stable installation.
- The real release key (GitHub secrets) is used only for stable releases, which keep failing without it.
- The nightly is a release build for arm64 only, so it stays small, under fixed file names (`Mentalibra_nightly_android_arm64.apk`, `Mentalibra_nightly_windows_x64_setup.exe`) for permanent download links.

## Consequences

- Testers get a working APK every night and can update in place (also via Obtainium).
- Anyone can build an APK that installs over a nightly; nightlies must only be downloaded from the release page and must never hold real family data.
- Since [ADR 0021](0021-the-app-updates-itself.md) a nightly finds its successors by itself. Because the test key is public, it does not rely on the signature of the APK for that, but on a second one whose key is secret. This protects updates, not the first download.
- 32-bit-only phones get no nightly; they use stable releases.
