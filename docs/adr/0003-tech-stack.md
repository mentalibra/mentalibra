# 0003 – Rust core, Automerge + iroh, Tauri 2 + Svelte 5

- Status: accepted
- Date: 2026-12-10

## Context

One codebase has to run on Android and Windows (later iOS, Linux, macOS), handle cryptography safely, work offline and stay fluid on cheap, older phones.

## Decision

- **Core in Rust** (`crates/`): data model, rules, fairness, storage, sync.
- **Automerge** (CRDT) for conflict-free data, **iroh** for direct, encrypted connections between devices.
- **Tauri 2** as the app shell, UI in **Svelte 5 + TypeScript** (small and fast).
- One **monorepo**, `mentalibra/mentalibra`.

## Consequences

- Tauri on Android is younger than native apps; anything close to the OS (notifications, background work, camera) goes into dedicated plugins (`plugins/android`).
- The biggest risks are checked with feasibility tests on real devices in milestone M0.
