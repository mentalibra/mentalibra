# Android plugins

OS-level features as Tauri plugins: local notifications, WorkManager for background work, UnifiedPush, and later camera scanning. Work starts in milestones M0/M2.

No plugin may use Google Play Services, Firebase or ML Kit ([ADR 0007](../../docs/adr/0007-android-without-google-services.md)); CI fails if one does.
