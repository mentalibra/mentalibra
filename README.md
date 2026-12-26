# Mentalibra

**A private family organizer that shares the mental load fairly – local-first, encrypted, no server and no cloud AI.**

> **Status:** early development (milestone M0 – feasibility tests). Not ready for everyday use yet.

## What it is about

Mentalibra keeps a household's shared appointments, tasks and responsibilities in one place and makes visible who carries what – not just the work itself, but also the remembering and planning. A local AI acts as a coordinator: it suggests who could take on a task, reminds people and prepares drafts.

Principles:

- **Private:** all data stays encrypted on your own devices. No cloud, no account, no external AI.
- **No server:** devices are equal and sync directly with each other (peer-to-peer). No device has to run all the time.
- **For every household:** any number of members, private spaces and freely defined circles.
- **Runs on cheap phones:** organizing always works, even without AI; AI features scale with the device.
- **Calm:** relieve, don't distract – no scores, no badges.

## Technology

| Building block | Technology |
| --- | --- |
| Core | Rust (`crates/`) |
| Sync | [Automerge](https://automerge.org) (CRDT) + [iroh](https://iroh.computer) (P2P) |
| App | [Tauri 2](https://tauri.app) + [Svelte 5](https://svelte.dev) + TypeScript (`apps/mentalibra`) |
| Local AI | llama.cpp, whisper.cpp (pluggable) |
| Platforms | Android and Windows (iOS, Linux, macOS later) |

## Repository layout

```text
crates/
  core/        data model, rule engine, fairness
  store/       encryption, keys, storage
  sync/        iroh + Automerge, device pairing
  dav/         CalDAV, CardDAV (IMAP later)
  ai/          interface to language and speech models
  update/      finds, checks and installs new versions of the app
apps/
  mentalibra/  Tauri app for Android and Windows
plugins/
  android/     Android-specific functionality
catalog/       open catalog of household tasks (data)
docs/
  adr/         architecture decision records
```

## Development

Requirements: [Rust](https://rustup.rs) (stable), Node.js 22, pnpm 10 and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system. For Android, also Android Studio with SDK and NDK.

```sh
pnpm install
pnpm dev                    # desktop app with live reload
pnpm tauri android dev      # on a connected Android device

pnpm lint && pnpm check && pnpm test      # frontend checks
cargo clippy --workspace --all-targets    # Rust checks
cargo test --workspace
cargo mutants                             # mutation tests for the core
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for more.

## Releases

- **Nightly:** daily pre-release from `main` under [Releases → nightly](https://github.com/mentalibra/mentalibra/releases/tag/nightly).
- **Stable:** signed versions with a Windows installer and an Android APK under [Releases](https://github.com/mentalibra/mentalibra/releases). Android needs no Play Store.

The app updates itself, nightlies as well ([ADR 0021](docs/adr/0021-the-app-updates-itself.md)).

## License

[GNU Affero General Public License v3.0 or later](LICENSE). Mentalibra is and stays free software, funded by donations.
