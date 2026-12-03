# bluewhale_clients

Windows and Android applications for the Bluewhale product line.

## Status

Pre-alpha. The product, architecture, domain, sync, client, and quality reviews (R1-R6) are approved, and the Phase 0 Rust + Tauri spike is complete. The Phase 3.1 shell is implemented: a Tauri 2 Windows application, the shared React + TypeScript interface with routing, design tokens, English and Simplified Chinese resources, typed IPC bindings generated from the Rust command boundary, and localized error handling. Phase 3.2 adds ledger management: first-run setup, multiple ledgers with separate SQLCipher databases, switching, and non-destructive recovery when a store cannot be opened. Phase 3.3 adds master data: accounts with opening balances, tags, owners, and custom groups; two-level categories; tags; counterparties; and archive behavior on every list. Phase 3.4 adds transactions: expense, income, and transfer entry with exact amounts, history grouped by ledger-local day, search and filters, editing, soft deletion, and a recovery view. Phase 3.5 adds the dashboard and reports: native balances, a converted net balance, monthly totals, day detail, cash flow, and category rankings, with an explicit incomplete state when an exchange rate is missing. Phase 3.6 adds settings: the ledger profile, the reporting currency, a time-zone change that requires confirmation, manual exchange rates with ledger-local effective dates, and keyboard shortcuts. Phase 3.7 adds sync: email magic-link sign-in, a DPAPI-protected device identity, enabling sync per ledger, manual and on-launch sync, a conflict queue, and device management; the server stores only encrypted operations. Phase 3.8 adds packaging and validation: unsigned MSI and NSIS installers, an end-to-end suite over the WebView2 DevTools protocol with axe scans, and a paginated transaction history verified with 10,000 entries; the installers are unsigned and the upgrade path is untested. Phase 4.1 and 4.3 add the Android application: a Tauri 2 Android project sharing the interface and the Rust core, ledger keys protected by a non-exportable Android keystore key, repeatable Windows build and emulator scripts, and the shared offline flows driven through Playwright's Android WebView support on an API 36 x86_64 emulator at phone width. Phase 4.2 adds background sync through WorkManager (a one-hour periodic run and a run when the app leaves the foreground), opt-in sync-failure notifications, ledger export through the Android document picker and the Windows save dialog, and an opt-in biometric or device-credential app lock. Phase 4.4 adds a lifecycle-driven app lock with a configurable grace period, a locked cold start that opens no database, a resume refresh of the sync screen, and new-device restore: a signed-in device lists the account's server ledgers, waits for an existing device to wrap the ledger key for it, and replays the retained operation log. Background sync and two-device restore are validated against the local server harness; TalkBack review, signed AABs, and a device matrix remain open.

The shared core lives in [bluewhale_core](https://github.com/BerryUIKI/bluewhale_core). The sync server is a separate private repository.

## Layout

| Path                | Responsibility                                                                             |
| ------------------- | ------------------------------------------------------------------------------------------ |
| `desktop/`          | Tauri 2 Windows application and its thin Rust command layer                                |
| `android/`          | Android build and run scripts; the Gradle project lives in `desktop/src-tauri/gen/android` |
| `ui/`               | Shared React user interface, features, localization, and styles                            |
| `packages/ipc/`     | Generated TypeScript bindings and the typed client for Tauri commands                      |
| `packages/config/`  | Shared TypeScript, ESLint, Prettier, Vite, and Vitest configuration                        |
| `packages/testkit/` | Test doubles, fixtures, and accessibility helpers                                          |
| `crates/`           | Rust runtime, Tauri command boundary, platform services, and test support                  |
| `e2e/`              | Browser, Windows, and Android end-to-end tests                                             |

The shared UI never contains financial logic. Tauri commands are thin adapters over the core use cases, and the Android fallback (a Compose application) can replace `android/` without touching `desktop/` or `ui/`.

## Documentation

The approved design and Phase 0 evidence live in the core repository: `docs/clients/CLIENT_DESIGN.md` and `docs/clients/SPIKE_RESULTS.md`. Start at its `docs/README.md`. Observed implementation results are recorded in [docs/verification.md](docs/verification.md).

## Build and test

The workspace is managed with pnpm 11 and Node 24 (see `.node-version`); Rust code is pinned to 1.97.1 by `rust-toolchain.toml`.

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
```

Build the interface before the Rust commands: the desktop crate embeds `ui/dist` when it is compiled. Run the application with `pnpm dev`, which starts Vite and the Tauri window; `pnpm build` produces the release bundles. The TypeScript bindings in `packages/ipc/src/bindings.ts` are generated from the Rust command signatures with `cargo run -p clients-ipc --bin export_bindings`, and a Rust test fails when the committed file drifts.

The Rust workspace builds `core-persistence` with vendored SQLCipher and OpenSSL, so the native Windows Perl and `nmake` requirement from the core applies here too. Run cargo from an environment that has `vcvars64.bat` applied and Strawberry Perl first on `PATH`; a small `target/build-env.bat` wrapper works. The core crates are pinned in [docs/development/core-pin.md](docs/development/core-pin.md).

For development against a separate data directory, set `BLUEWHALE_DATA_DIR` before starting the application.

The Android application builds with `pwsh -File android/build-debug.ps1` and runs on the emulator with `pwsh -File android/run-emulator.ps1`; [android/README.md](android/README.md) records the required SDK, NDK, JDK, and MSYS2 setup, the Gradle workaround for Windows, and the end-to-end runner.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the remaining prerequisites.

## Licensing

Copyright 2026 BerryUIKI.

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) for attribution.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Security issues are reported privately according to [SECURITY.md](SECURITY.md). Sign off every commit with `git commit -s`.
