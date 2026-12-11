# 0007 – Android without Google services, as free as possible

- Status: accepted
- Date: 2026-12-11

## Context

Mentalibra is open source and runs locally. On Android many apps depend on
Google Play Services, mostly for push (FCM) and image recognition (ML Kit).
Such apps do not run on phones without Google services (GrapheneOS,
LineageOS, /e/OS) and cannot be published on F-Droid. Spike
[#2](https://github.com/mentalibra/mentalibra/issues/2) checked where we stand.

## Decision

- Avoid proprietary libraries wherever possible; check this for every new
  dependency and technology choice.
- The Android app runs completely without Google Play Services and stays
  publishable on F-Droid.
- Push: local notifications after a sync, optional wake-up via UnifiedPush
  (for example ntfy). No FCM.
- Document scanning: our own detection in the Rust core modelled on FairScan
  (GPL-3.0), no ML Kit (#7). At most as an optional extra in a separate build.
- QR codes are read without Google (for example the Rust crate `rqrr`).
- CI enforces this (see below); a pull request that adds Play Services,
  Firebase, ML Kit, Play Core or Play Billing fails.

## What the spike found

- **Dependencies today are all free.** The Android shell only uses AndroidX,
  Material Components and Jackson (all Apache-2.0) plus Kotlin. Tauri's
  Android library, Automerge and iroh need no Google services. Rust crate
  licenses are checked by cargo-deny.
- **CI guard.** `scripts/check-no-google-services.mjs` scans the Gradle
  dependency tree and the classes inside every built APK for
  `com.google.android.gms`, `com.google.firebase`, `com.google.mlkit`,
  `com.google.android.play`, `com.google.android.datatransport`,
  `com.android.billingclient` and `com.android.installreferrer`.
- **Runs without Google services.** The CI job "Android without Google
  services" starts the app on a plain AOSP emulator image (no Play Services,
  no Play Store), checks that it keeps running without a crash and that the
  start screen renders, and keeps logcat and a screenshot as artifacts.
- **F-Droid review:**
  - All Java/Kotlin and Rust dependencies are free software. Google's Maven
    repository is only used for AndroidX and Material, which F-Droid accepts.
  - The "dependency metadata" block that the Android Gradle plugin adds to
    APKs is encrypted with a Google key; it is now switched off
    (`dependenciesInfo`), as F-Droid asks.
  - The committed Gradle wrapper JAR is fine; F-Droid's build server replaces
    it with its own Gradle.
  - Open for F-Droid publication (after v1): a reproducible build. This needs
    a pinned Rust toolchain instead of `stable`, path remapping
    (`--remap-path-prefix`) and a fixed `SOURCE_DATE_EPOCH`, then a
    comparison of two independent builds. Only then can F-Droid ship our
    signed APK.
  - Open: the sync spike (#1) uses iroh's public relays and DNS lookup run by
    n0. The relay software is free (MIT/Apache), and traffic stays end-to-end
    encrypted, but it is a third-party service. Whether F-Droid would flag
    this, and whether we offer own relays or LAN-only mode by default, is
    decided with the M0 results (#8).
- **Not covered by the emulator:** the system WebView. Phones without Google
  use another WebView build (for example Vanadium on GrapheneOS); a test on
  such a phone is still needed.

## Consequences

- Push is less immediate than with FCM; spikes #3 (local reminders) and #4
  (UnifiedPush) measure how much.
- Some convenient libraries (ML Kit scanning, Google barcode scanner, Play
  in-app updates) are off-limits; we use or build free alternatives.
- The emulator job adds roughly 15 minutes to every pull request.
