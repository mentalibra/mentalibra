# Spikes (M0)

Short feasibility tests before M1. Each spike has a page with the setup, how
to run it on real devices and the measured results. Lasting decisions that
follow from a spike are recorded as an ADR in [`docs/adr/`](../adr/README.md)
(issue #8).

| Issue | Spike | Status |
| --- | --- | --- |
| [#1](https://github.com/mentalibra/mentalibra/issues/1) | [Sync one entry between Android and Windows](sync-android-windows.md) | measured on real devices, passes |
| [#2](https://github.com/mentalibra/mentalibra/issues/2) | Android build without Google services: see [ADR 0007](../adr/0007-android-without-google-services.md) | CI guard and emulator test added, real phone without Google pending |
| [#3](https://github.com/mentalibra/mentalibra/issues/3) | [Local reminders survive 24 h idle](local-reminders.md) | 2 min to 8 h arrived on the low-end phone, 24 h to repeat |
| [#4](https://github.com/mentalibra/mentalibra/issues/4) | [Wake a phone via UnifiedPush](unifiedpush-wake.md) | Wi-Fi and mobile data measured, long idle pending |
| [#5](https://github.com/mentalibra/mentalibra/issues/5), [#6](https://github.com/mentalibra/mentalibra/issues/6) | [Local language model and speech recognition](local-ai.md) | language model measured on Dell and one phone; speech and low-end phone pending |
| [#7](https://github.com/mentalibra/mentalibra/issues/7) | [Document detection](document-detection.md) | measured on Dell and low-end phone; photo display fixed |
