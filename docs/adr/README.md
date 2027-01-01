# Architecture decision records (ADR)

Every important decision lives in its own short file: context, decision, consequences. New ADRs take the next free number and start from the [template](0000-template.md). A superseded decision is not deleted but marked "superseded by …".

| No. | Decision | Status |
| --- | --- | --- |
| [0001](0001-license-agpl.md) | License AGPL-3.0-or-later | accepted |
| [0002](0002-local-first-without-server.md) | Local-first, encrypted, equal devices without a server | accepted |
| [0003](0003-tech-stack.md) | Rust core, Automerge + iroh, Tauri 2 + Svelte 5 | accepted |
| [0004](0004-local-ai-as-coordinator.md) | Local AI as coordinator, organizing always works without AI | accepted |
| [0005](0005-ci-and-releases.md) | CI/CD with GitHub Actions, nightly and stable | accepted |
| [0006](0006-english-in-code-and-github.md) | English in code and on GitHub | accepted |
| [0007](0007-android-without-google-services.md) | Android without Google services, as free as possible | accepted |
| [0008](0008-nightly-android-test-key.md) | Nightly APKs with a public test key as a separate app | accepted |
| [0009](0009-one-ggml-for-language-and-speech.md) | Language model and speech recognition in one app (shared ggml) | accepted |
| [0010](0010-default-language-model-per-device-class.md) | Default language model per device class | accepted |
| [0011](0011-iroh-relays.md) | Relays: n0 public relays by default, configurable | accepted |
| [0012](0012-wake-and-background-sync-without-google.md) | Waking phones and syncing in the background without Google | accepted |
| [0013](0013-document-detection-after-the-shot.md) | Document detection after the shot, live preview later | accepted |
| [0014](0014-naming-of-classes-and-methods.md) | Naming of classes and methods | accepted |
| [0015](0015-local-reminders-with-exact-alarms.md) | Local reminders with exact alarms and a high-importance channel | accepted |
| [0016](0016-family-key-rotation.md) | Family key rotation and recovery sheets | accepted |
| [0017](0017-signed-device-log.md) | A signed device log decides who belongs to the household | accepted |
| [0018](0018-offline-speech-recognition-per-device-class.md) | Offline speech recognition per device class | accepted |
| [0019](0019-repair-of-contradicting-histories.md) | Repair of contradicting histories | accepted |
| [0020](0020-entries-at-the-root-of-an-area.md) | Every entry has a key of its own at the root of its area | accepted |
| [0021](0021-the-app-updates-itself.md) | The app updates itself with releases that the project has signed | accepted |
| [0022](0022-background-area.md) | A background area for each person that opens without the app PIN | accepted |
| [0023](0023-number-comparison-when-pairing.md) | Devices compare a number when pairing | accepted |
| [0024](0024-encrypted-backups-in-a-folder.md) | Encrypted backups in a folder of the household's choice | accepted |
| [0025](0025-daily-routines-that-count-back.md) | Daily routines that count back from their goal | accepted |
| [0026](0026-accompany-a-routine-and-keep-it-quiet.md) | Accompany a routine and keep it quiet | accepted |
| [0027](0027-week-plan-that-can-be-printed.md) | A week plan that can be printed | accepted |
| [0028](0028-responsibilities-that-are-offered.md) | Responsibilities that are offered, not assigned | accepted |
| [0029](0029-single-tasks-are-offered-too.md) | Single tasks are offered, too | accepted |
| [0030](0030-asking-again-stays-private.md) | Asking again stays private | accepted |
| [0031](0031-what-follows-is-worked-out.md) | What follows from a task is worked out, not stored | accepted |
| [0032](0032-a-question-with-two-answers-waits.md) | A question with different answers waits for somebody | accepted |
| [0033](0033-a-birthday-is-an-ordinary-event.md) | A birthday is an ordinary event with a gift ahead of it | accepted |
| [0034](0034-split-a-series-with-one-plan.md) | Split a series with one plan for all of its sections | accepted |
