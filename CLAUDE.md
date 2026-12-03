# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Current status

Pre-alpha. The design reviews R1-R6 are approved and the Phase 0 Rust + Tauri spike is complete. Phase 3.1 is implemented: the Tauri 2 Windows shell, the shared React interface with routing, design tokens, English and Simplified Chinese resources, persisted preferences, localized error handling, and TypeScript bindings generated from the Rust command boundary. Phase 3.2 adds ledger management: first-run setup, a device-local catalog, separate SQLCipher databases with DPAPI-protected keys, switching, and non-destructive recovery. Phase 3.3 adds master data: accounts with opening balances, tags, owners, and custom groups; two-level categories; tags; counterparties; and archive behavior on every list. Phase 3.4 adds transactions: expense, income, and transfer entry with exact amounts, a ledger-local history with search and filters, editing, soft deletion, and a recovery view. Phase 3.5 adds the dashboard and reports: native balances, a converted net balance, monthly totals, day detail, cash flow, and category rankings, with an explicit incomplete state when an exchange rate is missing. Phase 3.6 adds settings: the ledger profile, the reporting currency, a time-zone change that requires confirmation, manual exchange rates with ledger-local effective dates, and keyboard shortcuts. Phase 3.7 adds sync for the first device: email magic-link sign-in, a DPAPI-protected device identity, per-ledger enablement, manual and on-launch sync, conflicts, and device management. Phase 3.8 adds unsigned MSI/NSIS installers, a Playwright-over-CDP end-to-end suite with axe scans, and a paginated transaction history; the signed installer and the upgrade path remain unverified. Phase 4.1 and 4.3 add the Android application: the Tauri 2 Android project under `desktop/src-tauri/gen/android` (package `com.berryui.bluewhale`, minSdk 24, targetSdk 36), an Android keystore key protector in `clients-platform`, Windows build and emulator scripts under `android/`, and the shared offline flows driven through Playwright's Android WebView support on an API 36 x86_64 emulator. Phase 4.2 adds WorkManager background sync (periodic and when the app leaves the foreground), opt-in sync-failure notifications, ledger export through the Android document picker and the Windows save dialog, and an opt-in biometric or device-credential app lock that closes the ledger while locked. Phase 4.4 adds the lifecycle-driven app lock with a configurable grace period and a locked cold start, refresh of sync status when the app resumes, process-death recovery for the queue and the lock, and new-device restore by replaying the server's retained operation log after an existing device wraps the ledger key for the new device. Background sync and two-device restore are validated against the local server harness; TalkBack review, signed AABs, and the device matrix remain open.

## Purpose and release boundary

`bluewhale_clients` contains the Windows and Android applications for the Bluewhale product line and is intended to be open source. The shared core is in the sibling `bluewhale_core` repository. `bluewhale_server` is proprietary and closed source, and `bluewhale-ledger` is a proprietary Apple application used only as a behavioral reference.

Rules:

- Do not copy code, assets, fixtures, or documents from `bluewhale-ledger` into this repository.
- The Apache License, Version 2.0 applies (`LICENSE`); keep `NOTICE` (Copyright 2026 BerryUIKI) intact.
- Do not add a dependency on a specific closed-source server or on private Apple code.

## Workspace layout

| Path                      | Responsibility                                                                                                                                      |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `desktop/`                | Tauri 2 Windows application and its thin Rust command layer                                                                                         |
| `android/`                | Tauri 2 Android application, Kotlin plugins, and the committed Gradle project                                                                       |
| `ui/`                     | Shared React interface, features, localization, and styles                                                                                          |
| `packages/ipc`            | Generated TypeScript bindings and the typed command client                                                                                          |
| `packages/config`         | Shared TypeScript, ESLint, Prettier, Vite, and Vitest configuration                                                                                 |
| `packages/testkit`        | Test doubles, fixtures, and accessibility helpers                                                                                                   |
| `crates/clients-runtime`  | Application services composing core use cases: ledger catalog and management, master data, transactions, dashboards and reports, settings, and sync |
| `crates/clients-ipc`      | Tauri commands, DTOs, and bindings generation                                                                                                       |
| `crates/clients-platform` | Platform services, including the Windows DPAPI key protector                                                                                        |
| `crates/clients-testkit`  | Fake platform services and IPC harnesses                                                                                                            |
| `e2e/`                    | Browser, Windows, and Android end-to-end tests                                                                                                      |

Architectural rules:

- Financial logic lives in `bluewhale_core`. The UI, Tauri command handlers, Kotlin plugins, and test fixtures must not implement money rules, rounding, or balance calculations.
- Money crosses the IPC boundary as exact strings and integers; never as a JavaScript `number` for arithmetic.
- Tauri commands are thin adapters: validate transport input, call a runtime operation, map errors to stable codes.
- The shared UI never imports platform-specific code directly; platform services are injected.
- Generated files (`packages/ipc/src/bindings.ts`, the Android Gradle project) are committed and must be regenerated rather than hand-edited.
- Never commit keystores, signing certificates, passwords, or real financial data. Use synthetic fixtures.

## Commands

```text
pnpm install
pnpm format
pnpm lint
pnpm typecheck
pnpm test
pnpm --filter @bluewhale/ui build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo run -p clients-ipc --bin export_bindings   # regenerate the TypeScript bindings
pnpm dev                                        # Vite and the Tauri window
pnpm build                                      # release bundles
```

Build `ui/dist` before the Rust commands: the desktop crate embeds it at compile time. The workspace builds `core-persistence` with vendored SQLCipher and OpenSSL, so cargo commands also need the native Windows Perl and `nmake` environment described in the core repository. Android builds additionally need JDK 21, the Android SDK/NDK, and the Rust Android targets. Set `BLUEWHALE_DATA_DIR` to run against a separate data directory.

## Core dependency

The six core crates are consumed from `https://github.com/BerryUIKI/bluewhale_core` at a full revision, declared once in `[workspace.dependencies]` and recorded in `docs/development/core-pin.md`; the annotated `v0.1.0` tag remains on the previous integration pin `7e9cdef`, and the current pin `184f288` follows it for the category ranking report. `Cargo.lock` records the same revision. Local side-by-side development uses a gitignored `.cargo/local-core.toml` patch passed with `cargo --config .cargo/local-core.toml`; CI rejects the file when it exists. See ADR 0003 in the core repository.

## Development workflow

- Trunk-based development on `main`; small focused commits.
- Conventional Commits and Developer Certificate of Origin sign-off (`git commit -s`).
- A behavior, schema, or protocol change updates the design document and `CHANGELOG.md` in the same change.
- User-facing changes must remain keyboard operable, correctly announced by screen readers, and fully localized in English and Simplified Chinese (`en`, `zh-Hans`).
- Accessibility and localization checks are required for UI changes; record what was tested.

## Documentation

The approved design is in the core repository: `docs/clients/CLIENT_DESIGN.md` and `docs/clients/SPIKE_RESULTS.md`. Start at `docs/README.md` in `bluewhale_core`.

Do not present planned or unverified behavior as implemented. Record observed results with the exact command, environment, and date.
