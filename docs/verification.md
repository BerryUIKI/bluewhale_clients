# Verification record

Observed results for the client implementation. Planned or unverified behavior
is listed separately. The design lives in the core repository:
`docs/clients/CLIENT_DESIGN.md`, with the Phase 0 evidence in
`docs/clients/SPIKE_RESULTS.md`.

## Phase 3.1 shell (2026-11-26)

### Environment

| Item     | Value                                                                    |
| -------- | ------------------------------------------------------------------------ |
| Date     | 2026-11-26                                                               |
| Host     | Windows 10 Pro 10.0.19045, `x86_64-pc-windows-msvc`                      |
| Node     | 24.15.0                                                                  |
| pnpm     | 11.18.0                                                                  |
| Rust     | 1.97.1                                                                   |
| Tauri    | 2.12.7 (CLI 2.12.6)                                                      |
| WebView2 | Installed runtime, driven over the Chrome DevTools Protocol on port 9222 |

### Commands and results

| Command                                                 | Result                                                                                  |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| `pnpm install`                                          | Completed.                                                                              |
| `pnpm format`                                           | All files use Prettier style.                                                           |
| `pnpm lint`                                             | 0 problems.                                                                             |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                         |
| `pnpm test`                                             | 6 files, 24 tests passed.                                                               |
| `pnpm --filter @bluewhale/ui build`                     | 115 modules; JS 414.46 kB (130.29 kB gzip), CSS 11.82 kB (3.40 kB gzip).                |
| `cargo fmt --all --check`                               | Clean.                                                                                  |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                  |
| `cargo test --workspace`                                | 5 tests passed, including the bindings drift test.                                      |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok, with the recorded Tauri license exceptions. |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe`.                                             |
| GitHub Actions on `104b3db`                             | UI CI passed in 26 s; Windows desktop CI passed in 6 min 28 s.                          |

### Live shell check

The debug application was started with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` and driven
over the DevTools Protocol:

```text
document.title                  -> "Bluewhale"
typeof window.__TAURI_INTERNALS__ -> "object"
overview                        -> version 0.1.0, platform "windows / x86_64"
Settings link                   -> heading "Settings"
简体中文                        -> document lang "zh-Hans", heading "设置"
Dark appearance                 -> data-theme="dark"
```

The version and platform values are returned by the `app_info` Tauri command
through the generated bindings, so the check exercises the full path from the
React interface over Tauri IPC to the Rust command and back under the
production content security policy.

### Observations

- The bindings exporter and the `clients-ipc` test harnesses link Tauri and
  failed at startup with `STATUS_ENTRYPOINT_NOT_FOUND` until the crate embedded
  a Windows application manifest requesting Common Controls version 6. The
  build script now uses `tauri-winres` with `compile_for_everything`, so the
  manifest is present in binaries, tests, and the unit-test harness.
- The desktop crate embeds `ui/dist` at compile time, so the interface must be
  built before any Rust command that compiles the workspace.
- The production content security policy allows only the application origin
  and the Tauri IPC endpoint. The development policy additionally allows Vite's
  inline styles, scripts, and HMR socket.

### Not verified in this environment

- **Release bundles and installers:** only the debug build was produced; MSI and
  NSIS packaging belong to P3.8.
- **Development server path:** `pnpm dev` with Vite HMR under the development
  content security policy was not exercised.
- **Android:** the Android application is not implemented yet.
- **Accessibility automation:** no axe run and no manual NVDA/Narrator pass yet;
  semantic landmarks, the skip link, and visible focus are implemented but not
  verified with a screen reader.

## Phase 3.2 ledger management (2026-11-26)

### Changes

- The six core crates are pinned from the public repository at
  `7e9cdefb1415f206c653ccc77b1241c9ea9bbce2`; `Cargo.lock` records the revision
  and [development/core-pin.md](development/core-pin.md) records the pin and the
  annotated `v0.1.0` tag.
- A device-local ledger catalog, per-ledger SQLCipher databases initialized
  through the core ledger use case, user-scoped DPAPI key protection, the ledger
  IPC commands, and the first-run setup, ledger manager, switcher, and overview
  screens.

### Commands and results

| Command                                                 | Result                                                                                                                      |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `pnpm install`                                          | Completed.                                                                                                                  |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                          |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                             |
| `pnpm test`                                             | 8 files, 36 tests passed.                                                                                                   |
| `pnpm --filter @bluewhale/ui build`                     | 275 modules; JS 594.36 kB (185.30 kB gzip), CSS 20.14 kB (4.42 kB gzip).                                                    |
| `cargo fmt --all --check`                               | Clean.                                                                                                                      |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                      |
| `cargo test --workspace`                                | 23 tests passed: 4 IPC, 3 platform, 16 runtime.                                                                             |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok, with the recorded Tauri and SQLCipher licenses and the allowed core git source. |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe`.                                                                                 |
| Single-instance check                                   | A second launch exited with code 0 in 195 ms while the first instance stayed open.                                          |
| GitHub Actions on `9c1bebb`                             | UI CI passed in 29 s; Windows desktop CI passed in 13 min 31 s (cold build with SQLCipher and OpenSSL).                     |

### Live ledger check

The application was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p32`, the WebView2 debug endpoint, and a
clean data directory. The DevTools Protocol drove the interface:

1. The first-run setup appears for an empty catalog.
2. Creating `Household` with CNY and `Asia/Shanghai` opens the overview with the
   name, currency, time zone, and creation date.
3. `catalog.json` has schema version 1, names the new ledger as active, and
   contains no key material. `ledgers/<id>/ledger.db` and `ledger.key` exist; the
   key file is a 262-byte DPAPI blob, not a raw 32-byte key.
4. A second ledger, `Business`, is created and the switcher lists both.
5. Switching back to Household shows its profile.
6. Switching to Business shows its profile.
7. The inactive Household database was deleted to simulate a lost store.
8. After reloading the window, the ledger manager shows Household as
   unavailable with "The database file is missing.", its data location, Retry,
   and Remove from this device. Business remains active.
9. Retry reports that the ledger could not be opened.
10. The removal dialog explains that the database and key files stay in the data
    location.
11. Removing Household updates the catalog; Business remains. The Household key
    file is still on disk, and the database had been deleted by the simulation.

### Not verified in this environment

- **Release bundles and installers:** only the debug build was produced; MSI and
  NSIS packaging belong to P3.8.
- **Cross-user key access:** DPAPI is user-scoped, so another Windows user should
  see the key-unreadable recovery state; this was not exercised.
- **Single-instance bypass:** the plugin prevents a second launch of the same
  executable; copying the executable under another name and running it against
  the same data directory was not tested.
- **Catalog repair:** a corrupt `catalog.json` surfaces the error with a retry
  and is never overwritten; automatic repair is not implemented.
- **Android and release packaging:** unchanged from Phase 3.1.

## Phase 3.3 master data (2026-11-27)

### Changes

- Accounts, custom account groups, two-level expense and income categories, tags,
  and counterparties. Every record supports create, edit, archive, and restore;
  archived records stay in the snapshot and the screens hide them behind a
  show-archived toggle.
- The master-data snapshot is one typed command (`master_data`); every mutation
  is one command mapped to an approved core use case. New records append to the
  manual order; the interface does not edit positions.
- The account form collects an optional opening balance at creation, tags, a
  household-member owner, a custom group, a note, and the hidden and net-worth
  flags. The currency defaults to the ledger reporting currency and cannot
  change after creation.
- The interface adds accessible modal forms (Radix Dialog, React Hook Form,
  Zod) and English and Simplified Chinese resources for every screen.

### Commands and results

| Command                                                 | Result                                                                                                                      |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `pnpm install`                                          | Completed; added `@radix-ui/react-dialog` 1.3.1.                                                                            |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                          |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                             |
| `pnpm test`                                             | 12 files, 53 tests passed.                                                                                                  |
| `pnpm --filter @bluewhale/ui build`                     | 288 modules; JS 638.08 kB (193.74 kB gzip), CSS 21.55 kB (4.71 kB gzip). Vite reports one chunk above 500 kB.               |
| `cargo fmt --all --check`                               | Clean.                                                                                                                      |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                      |
| `cargo test --workspace`                                | 38 tests passed: 7 IPC, 3 platform, and 28 runtime, including 11 master-data tests and 1 database-access test.              |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok, with the recorded Tauri and SQLCipher licenses and the allowed core git source. |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe`.                                                                                 |
| GitHub Actions on `dad5ddb`                             | UI CI passed in 42 s; Windows desktop CI passed in 3 min 8 s; Core CI on `dc5012e` passed in 1 min 29 s.                    |

### Live master-data check

The final debug build was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p33c-20261127\data`,
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9417`, and a
clean data directory. The DevTools Protocol drove the interface:

1. First-run setup creates `Household` with CNY and `Asia/Shanghai`.
2. The Tags screen creates `Travel`; the Counterparties screen creates `Alex`
   with the household-member kind.
3. The Accounts screen creates `Main checking` with the checking type, an
   opening balance of `1250.50`, the `Travel` tag, and `Alex` as owner. The
   account row shows Checking, CNY, Travel, and Owner: Alex; the currency
   defaulted to the ledger reporting currency.
4. Archiving hides the account; Show archived reveals it with the Archived
   badge; Restore returns it.
5. The Categories screen creates the `Essentials` expense group and the
   `Groceries` category inside it; archiving and restoring the category works.
6. Reloading the window keeps the ledger active and the account, tag,
   counterparty, group, and category present.
7. `catalog.json` holds schema version 1, the ledger descriptor, and the active
   id, with no key material. `ledger.key` is a 262-byte DPAPI blob starting
   `01 00 00 00`; `ledger.db` does not start with the SQLite header.

### Observations

- The Tauri CLI build is required for the live check: a plain `cargo build`
  debug binary loaded the Vite development URL because Tauri treats a debug
  build as development, while `pnpm --filter @bluewhale/desktop build:debug`
  embeds `ui/dist`. CI uses the CLI build.
- The account form originally defaulted to USD; the live check showed a CNY
  ledger creating a USD account. The form now defaults to the active ledger's
  reporting currency.
- The owner list offers household members only, matching the account owner rule
  in the data model.
- An archived group cannot accept members in the core. Editing a category or
  account whose group is archived shows a hint, defaults to no group, and lets
  the save move the record out of the archived group.

### Not verified in this environment

- **Release bundles and installers:** only the debug build was produced; MSI and
  NSIS packaging belong to P3.8.
- **Master data in transactions and reports:** assigning categories, tags, and
  counterparties to entries belongs to P3.4 and P3.5.
- **Manual reordering:** new records append to the manual order; drag or move
  controls are not implemented.
- **Accessibility automation and Chinese screens:** dialog focus management and
  native controls are in place, but no axe or NVDA pass was run, and the Chinese
  screens were not reviewed manually; locale key parity and non-empty messages
  are tested.
- **Android and release packaging:** unchanged from Phase 3.1.

## Phase 3.4 transactions (2026-11-27)

### Changes

- The transactions screen lists expenses, incomes, transfers, and opening
  balances by ledger-local day, with search and filters for kind, account,
  category, tag, counterparty, and an inclusive ledger-local date range.
- The editor creates and edits expenses, incomes, and transfers. It defaults the
  occurrence time to the ledger time zone, reveals the received-amount field only
  for cross-currency transfers, and requires active accounts, categories, tags,
  and counterparties. Opening balances are listed and recoverable but cannot be
  edited.
- Soft deletion moves an entry to the recovery view, where it can be restored.
  The history shows a deleted-status message with a link to recovery.
- Amounts cross the IPC boundary as exact decimal strings with their currency
  scale; the runtime formats them, and the interface never parses or converts
  money. Occurrence times carry both the UTC instant and the ledger-local date
  and time.
- Ten interface tests cover the list, filters, creation, cross-currency
  transfers, editing, deletion and recovery, opening balances, and validation;
  the runtime and IPC layers add fourteen tests.

### Commands and results

| Command                                                 | Result                                                                                                                      |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                          |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                             |
| `pnpm test`                                             | 13 files, 63 tests passed.                                                                                                  |
| `pnpm --filter @bluewhale/ui build`                     | 298 modules; JS 674.13 kB (201.40 kB gzip), CSS 23.54 kB (5.04 kB gzip). Vite reports one chunk above 500 kB.               |
| `cargo fmt --all --check`                               | Clean.                                                                                                                      |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                      |
| `cargo test --workspace`                                | 52 tests passed: 10 IPC, 3 platform, and 39 runtime, including 11 transaction tests.                                        |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok, with the recorded Tauri and SQLCipher licenses and the allowed core git source. |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe`.                                                                                 |
| GitHub Actions on `e1e85fa`                             | UI CI passed in 33 s; Windows desktop CI passed in 3 min 26 s; Core CI on `e4df9b7` passed in 1 min 47 s.                   |

### Live transactions check

The final debug build was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p34d-20261127\data`,
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9417`, and a
clean data directory. The DevTools Protocol drove the interface:

1. Setup creates `Household` (CNY, `Asia/Shanghai`). A USD account,
   `Dollar savings`, is created with a `25.00` opening balance.
2. The `Travel` tag and the `Alex` counterparty are created.
3. An expense of `88.50` CNY is recorded in Cash/Food with the Travel tag,
   Alex, and the note Groceries. The row shows `−88.50 CNY` and the
   ledger-local time `12:10` (Asia/Shanghai).
4. An income of `5000.00` CNY in Cash/Salary is recorded with the note Salary.
5. A transfer of `100.00` CNY to Dollar savings with a received amount of
   `14.20` USD is recorded; the row shows `100.00 CNY → 14.20 USD` and
   `Cash → Dollar savings`.
6. The history shows four rows including the `25.00 USD` opening balance, which
   has no Edit action.
7. Search `groceries` returns one row, the Income kind filter returns one row,
   and the Dollar savings account filter returns two rows (the transfer and the
   opening balance); clearing restores all four.
8. Editing the income to `5200.00` updates the row and keeps its identity.
9. Deleting the expense moves it to Recovery; restoring it returns it to the
   history.
10. Reloading the window keeps all four rows and their values.
11. The data directory holds an encrypted ledger database and a 262-byte DPAPI
    key blob; `catalog.json` has no key material.

### Observations

- The occurrence default is computed in the ledger time zone with
  `Intl.DateTimeFormat`, sent as a local date-time, and interpreted by the
  runtime in the same zone. The device time zone never changes the ledger day.
- Opening balances are rejected by `UpdateTransactionUseCase`; the history hides
  Edit for that kind and offers delete and restore only.
- The editor clears kind-specific fields when the kind changes and warns when a
  current reference is archived, because archived accounts, categories, tags,
  and counterparties cannot receive new assignments.
- The transaction list keeps the previous rows visible while a debounced filter
  query runs, so typing in the search field does not blank the screen.
- A soft-deleted transaction cannot be edited; opening it shows a recovery
  notice with a link to the recovery view.

### Not verified in this environment

- **Balances, totals, and reports:** Phase 3.5; the transaction screen shows
  entries, not aggregates.
- **Reconciliation flags and note presets:** deferred to v1.1 by the product
  spec.
- **Release bundles and installers:** only the debug build was produced; MSI and
  NSIS packaging belong to P3.8.
- **Accessibility automation and Chinese screens:** no axe or NVDA pass was run,
  and the live check used English; locale key parity and non-empty messages are
  tested.
- **10,000-transaction performance and virtualization:** P3.8.
- **Android:** unchanged from Phase 3.1.

## Phase 3.5 dashboard and reports (2026-11-27)

### Changes

- The overview becomes the ledger dashboard: native-currency balances for every
  active account, the converted net balance, monthly income, expense, and
  savings, and a daily cash-flow list with each day's entries. A month selector
  moves between ledger months.
- A new Reports screen shows the month's cash-flow summary and a ranked list of
  expense or income categories with transaction counts and converted totals; the
  kind switches without leaving the page.
- Missing exchange rates produce an explicit incomplete state: the missing
  currency pair is named, native balances stay visible, and every converted total
  or ranking is hidden rather than shown as a partial sum.
- The core gained `LoadCategoryRankingUseCase`: a ledger-month ranking of
  expense or income categories in the reporting currency, with category and group
  names, transaction counts, deterministic ordering, and missing-rate errors.
  `LedgerReadSnapshot` now carries categories and category groups. The client pin
  advances from `7e9cdef` to `184f288`; no new tag was created.
- Five interface tests cover balances and day detail, month navigation, the
  missing-rate dashboard, the report ranking and kind switch, and the incomplete
  ranking; the runtime adds five dashboard tests and the IPC layer two.

### Commands and results

| Command                                                 | Result                                                                                                                                                        |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                                                            |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                                                               |
| `pnpm test`                                             | 14 files, 68 tests passed.                                                                                                                                    |
| `pnpm --filter @bluewhale/ui build`                     | 305 modules; JS 688.69 kB (204.37 kB gzip), CSS 24.38 kB (5.23 kB gzip). Vite reports one chunk above 500 kB.                                                 |
| `cargo fmt --all --check`                               | Clean.                                                                                                                                                        |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                                                        |
| `cargo test --workspace`                                | 59 tests passed: 12 IPC, 3 platform, and 44 runtime, including 5 dashboard tests.                                                                             |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok, with the recorded Tauri and SQLCipher licenses and the allowed core git source.                                   |
| Core `cargo test --workspace` on `184f288`              | Passed, including four new category-ranking tests.                                                                                                            |
| Core `cargo clippy`, `cargo deny`, `cargo doc`          | Clean.                                                                                                                                                        |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe`.                                                                                                                   |
| GitHub Actions on `d3fc247`                             | UI CI passed in 41 s; Windows desktop CI passed in 3 min 24 s; Core CI on `9f5411a` passed in 1 min 39 s (the feature commit `184f288` passed in 1 min 27 s). |

### Live dashboard and report check

The final debug build was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p35d-20261127\data`,
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9417`, and a
clean data directory. The DevTools Protocol drove the interface:

1. Setup creates `Household` (CNY, `Asia/Shanghai`).
2. Four transactions are recorded: Lunch `88.50` (Food), Bus `20.00`
   (Transport), and Salary `5000.00` (Salary) in November, plus October lunch
   `50.00` (Food) on 2026-10-15.
3. The dashboard shows Cash at `4841.50` CNY (the October expense counts in the
   all-time balance), a net balance of `4841.50` CNY, November income `5000.00`,
   expense `108.50`, savings `4891.50`, and a Nov 27 day detail with the three
   entries and signed amounts.
4. Previous month shows October: expense `50.00` and the October lunch entry;
   This month returns to November.
5. Reports show the expense ranking Food `88.50`, Transport `20.00`, total
   `108.50`; switching Kind to Income shows Salary `5000.00`.
6. A USD account, Dollar wallet, with a `25.00` opening balance is added. The
   dashboard reports the missing USD to CNY rate, keeps Cash `4841.50` CNY and
   Dollar wallet `25.00` USD, hides the net balance, and shows placeholders for
   the converted monthly totals.
7. Reports keep the complete expense ranking while marking the cash-flow section
   incomplete.
8. Reloading the window keeps the missing-rate state and all data.
9. The data directory holds an encrypted ledger database and a 262-byte DPAPI
   key blob.

### Observations

- The core dashboard converts every active transaction for the net balance, so
  any foreign-currency event anywhere in the ledger makes the conversion
  incomplete. The client still shows all native balances and names the first
  missing pair; converted totals are never partially presented.
- The category ranking and the dashboard cash flow are independent: a foreign
  opening balance can make the dashboard incomplete while the month's expense
  ranking remains complete.
- Month navigation sends a `YYYY-MM` value; the runtime interprets it on the 15th
  at noon in the ledger time zone, so month boundaries follow the ledger calendar
  rather than the device clock.
- The Reports kind switch reuses the same month and refetches only the ranking;
  the cash-flow summary does not reload.
- The dashboard keeps the ledger profile card and the unavailable and empty
  states from Phase 3.2.

### Not verified in this environment

- **Rate entry:** manual exchange-rate management is Phase 3.6; the live check
  exercised the missing-rate state rather than a complete conversion. Conversion
  with stored rates is covered by core and runtime tests.
- **Release bundles and installers:** only the debug build was produced; MSI and
  NSIS packaging belong to P3.8.
- **Accessibility automation and Chinese screens:** no axe or NVDA pass was run,
  and the live check used English; locale key parity and non-empty messages are
  tested.
- **10,000-transaction performance:** the dashboard is not yet exercised at that
  scale; P3.8.
- **Android:** unchanged from Phase 3.1.

## Phase 3.6 settings and localization (2026-12-01)

### Changes

- The Settings screen edits the ledger profile (name and emoji), the reporting
  currency, and the ledger time zone. A changed time zone is saved only after an
  explicit confirmation dialog, because it changes how entries are grouped into
  ledger days and months; stored instants are never rewritten.
- Manual exchange rates are recorded per source currency and effective date. The
  date is interpreted in the ledger time zone, a second manual rate for the same
  pair and day replaces the earlier revision, and the list shows the revision
  source with a toggle for replaced revisions.
- Keyboard shortcuts navigate without the mouse: `Alt+H` overview, `Alt+T`
  transactions, `Alt+R` reports, `Alt+S` settings, and `Alt+N` new transaction.
  They are ignored while typing in a field and listed on the Settings screen.
- `clients-runtime` gains a settings service (profile, settings, and rates)
  composed from the existing core use cases, and `LedgerService::refresh_active`
  re-reads the profile and settings after a change and keeps the catalog
  descriptor name and emoji in step without reopening the ledger.
- `clients-ipc` gains `settings_load`, `settings_profile_update`,
  `settings_update`, and `exchange_rate_set`; the generated bindings were
  regenerated and the drift test covers them.
- No core change was needed: `UpdateLedgerProfileUseCase`,
  `UpdateLedgerSettingsUseCase`, `SetManualExchangeRateUseCase`, and
  `ListExchangeRatesUseCase` are part of the pinned revision `184f288`.
- `cargo deny` now records RUSTSEC-2026-0620 (a scalar-multiplication bug in
  `curve25519-dalek`'s AVX-512 backend) for both repositories. The workspace
  builds the default serial and AVX2 backends and the advisory states that x25519
  multiplication is unaffected; version 5.0.0 is the latest release, so the
  ignore is removed once a fixed version ships.
- Tests: 10 runtime settings tests, one ledger-service refresh test, 2 IPC
  tests, 7 interface settings tests, and 5 shortcut unit tests.

### Commands and results

| Command                                                 | Result                                                                                                      |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                          |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                             |
| `pnpm test`                                             | 16 files, 80 tests passed.                                                                                  |
| `pnpm --filter @bluewhale/ui build`                     | JS 707.09 kB (208.18 kB gzip), CSS 24.53 kB (5.26 kB gzip). Vite reports one chunk above 500 kB.            |
| `cargo fmt --all --check`                               | Clean.                                                                                                      |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                      |
| `cargo test --workspace`                                | 72 tests passed: 14 IPC, 3 platform, and 55 runtime, including 10 settings tests and the refresh test.      |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok after recording the RUSTSEC-2026-0620 ignore.                    |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe` in 36.03 s.                                                      |
| Core `cargo deny check`                                 | advisories, bans, licenses, and sources ok with the same recorded ignore.                                   |
| GitHub Actions on `e12e142`                             | UI CI passed in 53 s; Windows desktop CI passed in 3 min 32 s; Core CI on `857f618` passed.                 |
| Core `Security audit` on `857f618`                      | Passed after the advisory ignore (scheduled run 46432888387 on 2026-11-30 had failed on RUSTSEC-2026-0620). |

### Live settings check

The debug build was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p36b-20261201\data`,
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9417`, and a
clean data directory. The DevTools Protocol drove the interface:

1. Setup creates `Household` (CNY, `Asia/Shanghai`).
2. A `Dollar wallet` account with a `25.00` USD opening balance makes the
   dashboard report the missing USD to CNY rate.
3. Settings renames the ledger to `Home` with the 🏠 emoji and saves; the shell's
   ledger switcher shows `Home` and no longer shows `Household`.
4. Selecting `Europe/Berlin` and saving opens the confirmation dialog; the time
   zone changes only after `Change time zone`, and the saved value is
   `Europe/Berlin`.
5. A manual rate of `7.245` from USD with the default effective date
   `2026-12-01` (today in the ledger zone) is saved and listed with the quote
   `7.245`.
6. The dashboard no longer shows the missing-rate notice and reports a net
   balance of `181.13` CNY (25.00 × 7.245 = 181.125, ties away from zero).
7. `Alt+R`, `Alt+S`, `Alt+T`, and `Alt+N` navigate to reports, settings,
   transactions, and the new-transaction screen.
8. Switching to Simplified Chinese shows `账本资料`, `手工汇率`, and `键盘快捷键`
   on the Settings screen; switching back restores English.
9. Reloading the window keeps the name `Home`, the rate `7.245`, and the time
   zone `Europe/Berlin`.
10. `catalog.json` records the ledger as `Home` with 🏠, the key file is a
    262-byte DPAPI blob, and the database files are the encrypted SQLCipher
    store.

### Observations

- Renaming a ledger updates three places: the database profile, the in-memory
  snapshot the shell reads, and the catalog descriptor the selector reads. The
  live check confirmed all three, including the catalog file after a reload.
- The confirmation dialog is the only path that sends
  `confirmTimeZoneChange: true`; cancelling leaves the stored zone unchanged.
  The live run exercised the confirming path, and an interface test covers the
  cancel path.
- Recording a rate clears the missing-rate state without any dashboard reload
  action from the user: the settings mutation invalidates the dashboard and
  report queries.
- Quote text is rendered from the stored exact ratio, so `7.2450` is listed as
  `7.245` and the decimal never passes through floating point.
- The workflow runs report that `actions/checkout@v4`, `actions/setup-node@v4`,
  and `pnpm/action-setup@v4` target Node.js 20 and are forced onto Node.js 24.
  The runs pass; upgrading those actions is separate maintenance.

### Not verified in this environment

- **Sync settings:** sync does not exist in the client yet, and Phase 3 forbids
  placeholder controls, so sync settings move to P3.7 with the sync screens.
- **Accessibility audit:** keys, focus order, dialog focus trapping, and labels
  were exercised by hand and asserted in tests, but no NVDA or axe run was made.
  A full audit and Chinese IME checks belong to P3.8.
- **Reporting-currency change with foreign balances:** covered by runtime tests;
  the live check changed the time zone and recorded rates, not the reporting
  currency.
- **Release bundles, 10,000-transaction performance, and Android:** unchanged
  from Phase 3.5.

## Phase 3.7 sync (2026-12-01)

### Changes

- Sign-in with an email magic link: the app requests the link, the user pastes
  the complete link or the token, and the first sign-in creates this device's
  Ed25519 signing key and X25519 agreement key and registers it with the server.
  Sessions refresh automatically; a rejected refresh returns the user to sign-in.
- Sync is enabled per ledger. Enabling generates the ledger data key, registers
  the ledger with its wrapped key envelope, queues every existing entity, and
  runs one sync. A ledger already registered on the server without a local key
  is reported as such, because protocol v1 has no envelope read for new devices.
- Every local mutation queues its change once sync is enabled: accounts and
  groups, categories and groups, tags, counterparties, transactions (including
  opening balances, soft deletion, and restore), the profile, the settings, and
  exchange rates including the revisions a new rate supersedes. A recording
  failure keeps the local change and is recorded for the repair action.
- The sync screen shows the state, last sync, pending changes, and conflicts;
  runs a manual sync; lists conflicts with keep-local and keep-remote actions;
  and lists devices with a revoke confirmation. The Settings screen links to it.
  The shell runs one sync when an enabled ledger opens.
- Revoking another device rotates the ledger data key, wraps the new version for
  every active device, and uploads the envelope set. Revoking this device signs
  out. Data already held by a revoked device stays readable there, as the design
  documents.
- `clients-ipc` gained twelve commands; the generated bindings were regenerated
  and the drift test covers them.
- A local harness in the server repository (`internal/app/harness_test.go`, run
  only when `BLUEWHALE_HARNESS_ADDR` is set) serves the real HTTP API with a
  capture mailer and an in-memory blob store, and exposes the captured magic
  links and table counts for the client check. It is test code only.

### Commands and results

| Command                                                 | Result                                                                                                                                                 |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                                                     |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                                                        |
| `pnpm test`                                             | 17 files, 86 tests passed.                                                                                                                             |
| `pnpm --filter @bluewhale/ui build`                     | JS 734.25 kB (214.08 kB gzip), CSS 24.69 kB (5.28 kB gzip). Vite reports one chunk above 500 kB.                                                       |
| `cargo fmt --all --check`                               | Clean.                                                                                                                                                 |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                                                 |
| `cargo test --workspace`                                | 92 tests passed, including 17 sync runtime tests and 2 sync IPC tests.                                                                                 |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok; adds the `CDLA-Permissive-2.0` allowance for `webpki-roots`.                                               |
| `pnpm --filter @bluewhale/desktop build:debug`          | Built `target/debug/bluewhale-desktop.exe` in 53.97 s.                                                                                                 |
| `go test ./internal/app -run TestSyncHarness`           | Harness session in an isolated PostgreSQL schema; served `127.0.0.1:18080`.                                                                            |
| `curl /debug/magic-links`, `curl /debug/summary`        | Returned the captured link and live table counts during the check below.                                                                               |
| GitHub Actions on `92528a5`                             | UI CI passed in 47 s; Windows desktop CI passed in 5 min 33 s; Core CI on `b288435` passed in 1 min 28 s; Server CI on `9e905f4` passed in 2 min 32 s. |

### Live sync check

The debug build was started with
`BLUEWHALE_DATA_DIR=D:\dev\scratch\bw-p37b-20261201\data`,
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9417`, and a
clean data directory. The harness ran with
`TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/bluewhale_test?sslmode=disable`
and `BLUEWHALE_HARNESS_ADDR=127.0.0.1:18080` in a fresh schema.

1. Setup creates `Household` (CNY, `Asia/Shanghai`).
2. The sync screen saves `http://127.0.0.1:18080` as the server address.
3. A magic link is requested for `owner@example.invalid`; the harness exposes
   the captured link, the app receives it pasted back, and sign-in succeeds.
4. Enabling sync registers the ledger and pushes the bootstrap: the harness
   reports `devices: 1, ledgers: 1, operations: 8, sessions: 1`.
5. Renaming the ledger to `Home` and running a manual sync reports `Pushed 1`
   and raises the harness count to `operations: 9`.
6. The device list shows the current device with the marker.
7. Reloading the window keeps the session, the enabled ledger, and the last sync
   time; the sync page still shows `This ledger syncs with your account.`
8. Switching to Simplified Chinese shows `立即同步` and `此账本已与账户同步`.
9. The data directory holds `sync/config.json`, `sync/account.json` (server,
   email, device identity and name; no secrets), a 294-byte `device.bin`, a
   358-byte `tokens.bin`, and per ledger a `state.json`
   (`registered`, `bootstrapped`, key version 1, last sync) and a 262-byte
   `v1.key`; all three binary files are DPAPI blobs.

### Observations

- The bootstrap queued the whole initial ledger, so a fresh ledger produced
  eight operations before the first manual sync; the rename added exactly one
  more, which confirms the queue covers both the backfill and later mutations.
- The access token is short-lived, so the refresh path was exercised by the
  runtime tests (a rejected push rotates once and retries) rather than by the
  live check.
- The harness uses the production request handlers, authentication, device
  binding, and operation log; only mail delivery and object storage are fakes.
- A second sign-in creates a new device identity because the server does not
  bind a new session to an existing device; stale device entries are revoked
  from the device list.

### Not verified in this environment

- **New-device enrollment:** protocol v1 has no endpoint that returns a wrapped
  ledger key, so a second device cannot join; the interface says so and no
  control is offered.
- **Launch sync trigger:** the shell runs one sync when an enabled ledger opens,
  and the code path is the same as the manual command, but the reload step could
  not distinguish an automatic run from the stored last-sync time.
- **Real multi-device conflicts:** the conflict queue and both resolutions are
  covered by runtime tests over two engines; the live harness had a single
  device, so no conflict was produced against the real server.
- **Snapshots:** upload and restore are not part of this phase.
- **Accessibility audit and Chinese IME:** labels, roles, and keyboard
  operation are asserted in tests; no NVDA or axe run was made.
- **Harness serving mode:** Server CI runs `go test ./...`, where the harness
  skips without `BLUEWHALE_HARNESS_ADDR`; the interactive harness therefore
  runs outside CI and is recorded here from its local run.

## Phase 3.8 packaging and validation (2026-12-01)

### Changes

- The transaction history renders in pages of one hundred with a show-more
  control and a running count; the recovery view uses the same list.
- A Playwright suite connects to the built application over the WebView2
  DevTools protocol and drives the offline flows: setup, an account in another
  currency, expense and income entry, search and filters, editing, soft deletion
  and recovery, reports, settings with a manual exchange rate, keyboard
  shortcuts, dialog keyboard handling, and Chinese composition input. It runs
  axe (`wcag2a`, `wcag2aa`) on the main screens and fails on serious or critical
  findings. The suite is a local check: the hosted Windows image starts the
  application but never opens the DevTools endpoint (see below).
- A `seed_ledger` example writes synthetic ledgers and `pnpm e2e:perf` measures
  startup, the first list render, search, and show-more against ten thousand
  entries.
- The Tauri bundler produces an MSI and an NSIS installer. Both are unsigned:
  the project has no code-signing certificate. A manual and tag-triggered
  workflow builds them on Windows, prints each Authenticode status, writes
  SHA-256 checksums, and uploads the artifacts. `docs/packaging.md` records the
  build, verification, installation, data retention, and signing steps.
- A placeholder audit found no TODO, FIXME, or coming-soon markers; every
  disabled control is a pending or unavailable state.

### Commands and results

| Command                                                 | Result                                                                                                                   |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `pnpm format`, `pnpm lint`                              | Clean; 0 problems.                                                                                                       |
| `pnpm typecheck`                                        | Clean for `@bluewhale/ipc` and `@bluewhale/ui`.                                                                          |
| `pnpm test`                                             | 17 files, 87 tests passed, including the paginated-history test.                                                         |
| `pnpm --filter @bluewhale/ui build`                     | JS 734.87 kB (214.25 kB gzip), CSS 24.69 kB (5.28 kB gzip). Vite reports one chunk above 500 kB.                         |
| `pnpm e2e`                                              | 11 steps passed, twice in a row, against the debug build.                                                                |
| `pnpm e2e:perf`                                         | Seeding 10,000 entries took 32.4 s; startup 828 ms, first list render 1,916 ms, search 1,381 ms, show-more 403 ms.       |
| `cargo fmt --all --check`                               | Clean.                                                                                                                   |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean.                                                                                                                   |
| `cargo test --workspace`                                | 92 tests passed.                                                                                                         |
| `cargo deny check`                                      | advisories, bans, licenses, and sources ok.                                                                              |
| `pnpm build`                                            | MSI and NSIS built in the release profile with LTO.                                                                      |
| `Get-FileHash`, `Get-AuthenticodeSignature`             | MSI 6,569,984 bytes, SHA-256 `03b49d47…344a5e`, NotSigned; NSIS 4,772,972 bytes, SHA-256 `9f926e2a…e64494c1`, NotSigned. |
| GitHub Actions on `5b259db`                             | UI CI and Windows desktop CI passed.                                                                                     |

### Installer check

1. `pnpm build` finished with `Finished 2 bundles`: the MSI (6.27 MiB) and the
   NSIS installer (4.55 MiB).
2. Both files report `NotSigned`.
3. NSIS silent install (`/S`) exited 0 and installed
   `bluewhale-desktop.exe` (14,750,720 bytes) and `uninstall.exe` into
   `C:\Users\<user>\AppData\Local\Bluewhale`.
4. The installed application was started with a temporary data directory and a
   debugging port; WebView2 answered on the port (`Edg/136.0.3240.92`), and the
   data directory was created with its `ledgers` folder.
5. Silent uninstall (`uninstall.exe /S`) exited 0; the install directory is
   gone and the temporary data directory remains.
6. The MSI quiet install (`msiexec /i … /qn`) exited 1603; its log records
   `MSI_LUA: Installation UI level is silent, no credential elevation is
possible`. The MSI installs per machine and needs an elevated shell, so it
   was not installed or uninstalled in this session.

### Accessibility and input

- axe reports no serious or critical violations on the overview, transaction
  history, reports, settings, and sync screens; the suite fails when one
  appears.
- The keyboard path opens and closes a dialog with Enter and Escape, and the
  `Alt+T`, `Alt+R`, and `Alt+S` shortcuts navigate.
- Chinese composition input was driven through CDP with
  `Input.imeSetComposition` (composition text `zhongwen` reached the focused
  field) followed by `Input.insertText` (`中文账本` committed and saved).

### Phase 3 exit criteria

| Criterion                                           | Status                                                                                                                                                                                      |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| All v1 flows work offline and with sync enabled     | Offline flows pass the end-to-end suite; sync is covered by its runtime tests and the local server-harness check, not by this suite.                                                        |
| Windows accessibility and Chinese IME checks pass   | Automated axe, keyboard, and composition checks pass. A screen-reader pass with NVDA or Narrator and a manual Microsoft Pinyin check have not been performed.                               |
| 10,000 transactions remain usable                   | Met: the measured startup, first render, search, and show-more times stay within the recorded budgets.                                                                                      |
| Signed installer installs, upgrades, and uninstalls | Not met. The installers are unsigned; NSIS install and uninstall are verified, the MSI needs elevation and is unverified, and the upgrade path is untested until the first release version. |
| No placeholder controls                             | Met: the audit found none.                                                                                                                                                                  |

### Not verified in this environment

- **Code signing and upgrades:** no certificate exists, and 0.1.0 has no
  predecessor version to upgrade from.
- **MSI installation:** blocked by the per-machine privilege requirement in a
  non-elevated session.
- **Screen reader and manual IME:** an NVDA or Narrator pass and a Microsoft
  Pinyin pass need a person at the machine.
- **End-to-end suite in CI:** the hosted Windows image starts the application
  and spawns WebView2 processes but never opens the DevTools endpoint, with or
  without an explicit user-data directory; the suite therefore runs locally.
- **Android packaging:** Phase 4.

## Phase 4.1 Android shell and 4.3 offline flows (2026-12-01)

### Changes

- The Tauri 2 Android project is generated into `desktop/src-tauri/gen/android`
  and committed with its Kotlin glue, so the Windows scripts can assemble
  without running the Tauri CLI. The package is `com.berryui.bluewhale`; the
  Gradle project compiles and targets API 36.
- `clients-platform` gains `AndroidKeyProtector`. It reaches the Android
  keystore through the Java VM that the Tauri runtime installs in `ndk-context`,
  generates a 256-bit AES-GCM key inside the keystore, and binds each blob to its
  ledger with the ledger context as associated data. A protected 32-byte key is
  a 61-byte blob (version byte, 12-byte IV, ciphertext, 16-byte tag).
- The desktop shell stops compiling the single-instance plugin on Android, and
  sync device registration reports `android` and "Android device".
- The shell navigation wraps at narrow widths instead of overflowing, which
  also keeps dialogs centred on the phone-width WebView.
- `android/build-debug.ps1` builds the interface, the Rust library for
  `x86_64-linux-android`, copies it into the Gradle project, regenerates the
  support files the Tauri CLI writes, removes the previous APK (a stale output
  made Gradle leave padding behind and double the file size), and runs
  `assembleX86_64Debug` with the Rust tasks excluded. The Tauri CLI's Android
  build cannot be used on Windows: it sets `TARGET_CC` to a path whose
  backslashes MSYS2 `make` strips while compiling the vendored OpenSSL.
- `android/run-emulator.ps1` boots the AVD, installs the APK, launches the
  application, and forwards the WebView DevTools socket for manual inspection.
- The offline flows moved to `e2e/flows.mjs` and are shared with
  `e2e/android/run.mjs`, which drives them through Playwright's Android WebView
  support, checks hardware back, kills the process with `am force-stop`, and
  reads the ledger files back through `run-as`.

### Commands and results

| Command                                                                                           | Result                                                                                                                                                                                         |
| ------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo check --target x86_64-linux-android -p clients-platform -p clients-runtime -p clients-ipc` | Passed in 9m07s, including vendored OpenSSL and SQLCipher for the target.                                                                                                                      |
| `pwsh -File android/build-debug.ps1`                                                              | First build 12m00s, APK 257,065,290 bytes; after deleting the app build directory, 257,065,286 bytes. Incremental builds finish in seconds.                                                    |
| `adb install` and `am start -W`                                                                   | The APK installed; the first cold start took 4,554 ms. The end-to-end run measured 1,429 ms after clearing the data.                                                                           |
| `node e2e/android/run.mjs`                                                                        | 12 steps passed twice in a row: nine shared flows, hardware back, reopen after `am force-stop`, and the on-device files. Cold starts 1,429 ms and 3,077 ms; warm starts 1,241 ms and 1,725 ms. |
| `pnpm e2e`                                                                                        | 11 desktop steps passed against the rebuilt application.                                                                                                                                       |
| `pnpm format`, `pnpm lint`, `pnpm typecheck`, `pnpm test`                                         | Clean; 17 files and 87 tests passed.                                                                                                                                                           |
| `cargo fmt --all --check`                                                                         | Clean.                                                                                                                                                                                         |
| `cargo clippy --workspace --all-targets -- -D warnings`                                           | Clean.                                                                                                                                                                                         |
| `cargo test --workspace`                                                                          | 92 tests passed.                                                                                                                                                                               |
| `cargo deny check`                                                                                | Advisories, bans, licenses, and sources ok; the advisory database was refreshed with the local proxy disabled after the configured proxy was found stopped.                                    |

### Emulator check

1. Device: `sdk_gphone64_x86_64`, Android 16 (API 36), x86_64, 1080×2400 at
   420 dpi (Pixel 6 AVD `bluewhale-api36`, phone-width layout).
2. The application installed and started; the first-run setup screen rendered
   the shared interface with the Android system status bar.
3. The twelve steps above passed, including axe scans (`wcag2a`, `wcag2aa`,
   no serious or critical findings) on the overview, transaction history,
   reports, settings, and sync screens at phone width.
4. Hardware back (`adb shell input keyevent 4`) returned from Reports to the
   Sync screen; Tauri's Android plugin walks the WebView history and closes the
   activity at the root.
5. `am force-stop` followed by `am start -W` reopened the last ledger ("Home")
   with its transactions ("Lunch with Alex") and a balance, so the
   keystore-wrapped key and the SQLCipher database reopen after process death.
6. `run-as com.berryui.bluewhale ls -lR ledgers` shows one ledger directory with
   `ledger.db` (4,096 bytes plus WAL), `ledger.db-shm`, `ledger.db-wal`, and
   `ledger.key` (61 bytes).

### Observations

- The first build compiles OpenSSL and SQLCipher for the target and took twelve
  minutes; later builds reuse them.
- The emulator's package state became inconsistent across sessions: sideloaded
  APKs installed but no third-party activity resolved (`START_CLASS_NOT_FOUND`),
  while system applications started. Restarting with `-wipe-data` fixed it; the
  Android README records the symptom.
- Platform 37 in the SDK is a preview; an APK built with compileSdk 37 installed
  but could not be started on the API 36 release image, so the project targets 36.
- Playwright's `connectOverCDP` cannot attach to the Android WebView browser
  endpoint (`Browser.setDownloadBehavior` is unsupported), so the runner uses
  the experimental `_android` API and the WebView's page target instead.
- A freshly started WebView exposes its DevTools socket before its page target;
  the runner races `page()` with a timeout and retries, and it reopens the
  Playwright device after `am force-stop` so the relaunched WebView is
  discovered.

### Not verified in this environment

- **Other Android versions and physical devices:** only the API 36 x86_64
  emulator; minimum SDK is 24, but nothing ran on API 24–35 or on arm64
  hardware.
- **Device sync and app lock:** the sync screen renders, but sign-in, sync,
  conflicts, and device management were not exercised on Android, and there is
  no BiometricPrompt lock yet.
- **Background work, export, notifications:** WorkManager, SAF export, and
  notifications are deferred.
- **TalkBack and 10k performance:** no screen-reader pass and no large-ledger
  measurement on the device.
- **Signed AAB and device matrix:** no upload key was used in this increment and
  no Play upload was attempted.
- **Android CI:** the Gradle build runs locally on Windows only; no Android job
  is part of CI yet.

## Phase 4.2 Android platform plugins (2026-12-02)

### Changes

- Background sync: WorkManager enqueues a one-hour periodic job with a network
  constraint when the application starts and a one-time job when the activity
  stops. The worker runs in a process without an activity: it loads the native
  library, installs the JavaVM into the keystore protector, opens the ledger
  service, and synchronizes every ledger with sync enabled. Failures are
  recorded per ledger and can post an opt-in notification.
- The application lock: an opt-in device setting that prompts for biometrics or
  the device credential through a custom Tauri Android plugin, closes the open
  ledger and its database connection when the user leaves the task or when the
  app starts with the lock enabled, refuses ledger switching, creation, and
  removal while locked, and reopens the ledger after the prompt. Android
  engages the lock natively from `onUserLeaveHint`; WebView visibility events
  are not used because they also fire around system dialogs, and the native
  hook checks the setting before it closes anything.
- Ledger export: the core export document written through the Android document
  picker (`ACTION_CREATE_DOCUMENT`) or the Windows save dialog
  (`tauri-plugin-dialog`), with a Settings action that reports saved or
  canceled.
- `clients-runtime`: the export service over the core use case, device
  settings in `device.json`, ledger close/reopen and per-ledger database
  access for background work, and `sync_enabled_ledgers` with its summary.
- `clients-ipc`: `platform_capabilities`, `device_settings`,
  `device_settings_update`, `app_lock_status`, `app_lock_lock`,
  `app_lock_unlock`, `notification_status`, `notification_set_enabled`, and
  `ledger_export`, plus the platform bridge the Android application installs.
- The Android project gains the Kotlin platform plugin, the WorkManager worker
  and scheduling, the notification channel, the native lock hook, and the
  WorkManager and biometric AndroidX dependencies; the manifest declares
  `POST_NOTIFICATIONS` and the notification texts have English and Simplified
  Chinese resources.
- Tests: runtime tests for export, device settings, close/reopen, per-ledger
  access, and background sync against the scripted server; IPC tests for the
  capabilities and device settings; interface tests for the export,
  notification, and app-lock sections and the lock screen; and two emulator
  runners.

### Commands and results

| Command                                                                                           | Result                                                                                                                                                                                                                                          |
| ------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo fmt --all --check`                                                                         | Clean.                                                                                                                                                                                                                                          |
| `cargo clippy --workspace --all-targets -- -D warnings`                                           | Clean.                                                                                                                                                                                                                                          |
| `cargo test --workspace`                                                                          | 108 tests passed (19 IPC, 86 runtime, 3 other); the OpenSSL PDB linker warnings are benign.                                                                                                                                                     |
| `cargo deny check`                                                                                | The advisory database could not be fetched (the local proxy and a direct GitHub connection were unavailable); `cargo deny --offline check` passed with the database refreshed earlier the same day: advisories, bans, licenses, and sources ok. |
| `cargo check --target x86_64-linux-android -p clients-platform -p clients-runtime -p clients-ipc` | Passed in 1m43s. The application crate's Android code compiles in the Gradle build, which produced the APK.                                                                                                                                     |
| `pnpm format`, `pnpm lint`, `pnpm typecheck`, `pnpm test`                                         | Clean; 18 files and 96 tests passed.                                                                                                                                                                                                            |
| `node e2e/android/platform.mjs`                                                                   | 6 steps passed: capabilities, first-run setup, notification permission and toggle, app lock with the device credential, document-picker export, and state restoration.                                                                          |
| `node e2e/android/sync.mjs`                                                                       | 5 steps passed against the local harness: sign-in and enable, queued entry, background push, and the failure notification.                                                                                                                      |
| `node e2e/android/run.mjs`                                                                        | 12 offline steps passed on the new build.                                                                                                                                                                                                       |
| `pnpm e2e`                                                                                        | 11 desktop steps passed on the rebuilt application.                                                                                                                                                                                             |
| Windows export (manual)                                                                           | The native Save As dialog appeared; the file was written at the chosen path (2,851 bytes, `export_version` 1, profile Household, one account) and the interface reported the saved file.                                                        |
| GitHub Actions on `eba24fb`                                                                       | UI CI passed in 1 min 0 s; Windows desktop CI passed in 5 min 29 s; Core CI on `7c07400` passed in 1 min 50 s.                                                                                                                                  |

### Emulator checks

Platform runner (API 36 x86_64, `sdk_gphone64_x86_64`):

1. `platform_capabilities` reports export, SAF export, notifications,
   biometric, and background sync; the settings screen shows the export,
   notification, and app-lock sections.
2. Enabling notifications requests `POST_NOTIFICATIONS`; the system dialog was
   allowed through `uiautomator`, and the status reports the permission granted
   and the preference enabled.
3. With a temporary device PIN set, enabling the app lock and leaving the task
   (HOME) locks the application; returning shows the lock screen. Unlock opens
   the biometric prompt (the emulator has no enrolled fingerprint, so the
   device-credential fallback appeared) and the PIN reopened the ledger.
4. Export opens the documents picker in Downloads; saving produced
   `bluewhale-Household-2026-12-02.json` (2,851 bytes), pulled and validated
   (version 1, the Household profile, one account).
5. The runner disabled notifications, disabled the app lock, and cleared the
   PIN afterwards.

Background sync runner (PostgreSQL 17.7 on port 55432 and the server harness on
`127.0.0.1:18080`, forwarded with `adb reverse`):

1. A fresh account signed in, registered the device, enabled sync for the
   ledger, and performed the bootstrap sync (the harness recorded the account,
   device, ledger, and operations).
2. A new transaction was queued locally (`pending` 1), the app was sent to the
   background, and the scheduled one-time worker ran; the harness operation
   count rose from 26 to 27 and the interface reported a new last-sync time
   with no pending entries.
3. With the port forward removed, the worker failed and the notification
   appeared with the title "Sync failed" and the text "Open Bluewhale to
   review the problem; your data stays on this device."; the forward was
   restored and notifications disabled.

### Observations

- The emulator's network reports `PARTIAL_CONNECTIVITY` and cannot reach the
  internet, so WorkManager holds network-constrained work. The runner forces
  the scheduled job; a device with validated connectivity runs the work on its
  own, and the runner also accepts an automatic run.
- `pm clear` resets the notification permission on this build; the sync runner
  grants it after clearing.
- The system dialogs (permission, credential prompt, document picker, Windows
  Save As) are outside the WebView; they were driven with `uiautomator`, `adb
input`, and `SendKeys`.
- The export JSON is built in memory by the core use case (the core API
  returns a string) and was 2.8 KB for a fresh ledger; a streaming writer is a
  future improvement.
- The app lock has no grace period and relies on the activity lifecycle; a
  user who leaves through a system dialog keeps the app unlocked.

### Not verified in this environment

- **Fingerprint and face prompts:** the emulator has no enrolled biometric, so
  only the device-credential fallback was exercised.
- **Physical devices and other Android versions:** only the API 36 x86_64
  emulator; the minimum SDK is 24.
- **Lock edge cases:** grace periods, process death while locked and the
  keystore-level key clearing remain for P4.4.
- **Multi-device sync:** conflicts and revocation on a second Android device
  are not exercised; the harness covered one device.
- **TalkBack, 10k performance, signed AAB, device matrix:** deferred to P4.5.
- **Advisory database refresh:** the network fetch failed; the offline check
  used the cache from the earlier refresh.

## Phase 4.4 sync status, app lock, and new-device restore (2026-12-03)

### Changes

- The application lock now follows the Android activity lifecycle instead of
  only the leave-task hint. Leaving the foreground closes the open ledger and
  arms an optional grace period; returning reopens the ledger inside the
  deadline or leaves it locked. The grace is immediate by default and can be 30
  seconds, 1 minute, or 5 minutes (`device.json`, capped at one hour).
- With the lock enabled, the desktop and Android shells construct the ledger
  service closed, so a killed process shows the lock screen without opening or
  decrypting a database. A runtime test asserts the closed start.
- `onStart` requests the foreground and `onStop` the background, skipped for
  configuration changes and an active document picker. The native bridge emits
  `app-locked` and `app-resumed`; the interface invalidates the lock state and,
  on resume, the sync queries, so a background run's result appears without a
  reload.
- Sync protocol v1 gains `GET /v1/ledgers/{ledger_id}/keys`, returning the
  requesting device's envelopes (one per key version; an empty list means the
  device is not enrolled). The core contract, fixtures, and the server's pinned
  contract copy were updated in core `e86fa7a` and server `24e9bf8`; the client
  pin advances to `e86fa7a`.
- When a device syncs, it compares the account's active devices with the ones it
  has wrapped the current ledger key for and uploads envelopes for the full
  active set when a device has joined (`enrolled_devices` in `LedgerSyncState`).
- Restore: `remote_ledgers` lists the server's ledgers and marks local ones;
  `restore` reads the device's envelopes, unwraps the ledger key, creates an
  empty SQLCipher database protected by the platform protector, saves the sync
  key material, replays the retained operation log from cursor 0, adds the
  ledger to the catalog, and selects it. A failure removes the partial
  directory. No snapshot upload or object storage is used; the design's snapshot
  path remains a future optimization.
- `clients-ipc` gains `sync_remote_ledgers` and `sync_restore_ledger`; the
  interface adds a restore page reachable from first-run setup and the ledger
  list, a pending-authorization explanation whose retry re-runs the restore, and
  a navigation that waits for the catalog refetch.
- A `device_a` example acts as the second device for host and emulator checks;
  `e2e/android/restore.mjs` covers restore and conflicts, and `platform.mjs` and
  `sync.mjs` extend the lock and background checks.

### Environment

| Item           | Value                                                                                           |
| -------------- | ----------------------------------------------------------------------------------------------- |
| Date           | 2026-12-03                                                                                      |
| Host           | Windows 10 Pro 10.0.19045, `x86_64-pc-windows-msvc`                                             |
| Node / pnpm    | 24.15.0 / 11.18.0                                                                               |
| Rust           | 1.97.1                                                                                          |
| Emulator       | `sdk_gphone64_x86_64`, Android 16 (API 36), `x86_64`, serial `emulator-5554`                    |
| Server harness | `bluewhale_server` `TestSyncHarness` on `127.0.0.1:18080`, PostgreSQL 17.7 on `127.0.0.1:55432` |
| Core pin       | `e86fa7ab457ad3506cdfbb1428fa410c35cdbc53`                                                      |

### Commands and results

| Command                                                                                           | Result                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm format`, `pnpm lint`, `pnpm typecheck`                                                      | Clean.                                                                                                                                                                                                                                                                                                                  |
| `pnpm test`                                                                                       | 19 files, 101 tests passed.                                                                                                                                                                                                                                                                                             |
| `cargo fmt --all --check`                                                                         | Clean.                                                                                                                                                                                                                                                                                                                  |
| `cargo clippy --workspace --all-targets -- -D warnings`                                           | Clean.                                                                                                                                                                                                                                                                                                                  |
| `cargo test --workspace`                                                                          | 115 tests passed (24 IPC, 88 runtime, 3 other); the OpenSSL PDB linker warnings are benign.                                                                                                                                                                                                                             |
| `cargo deny check`                                                                                | advisories, bans, licenses, and sources ok.                                                                                                                                                                                                                                                                             |
| `cargo check --target x86_64-linux-android -p clients-platform -p clients-runtime -p clients-ipc` | Passed in 1m09s.                                                                                                                                                                                                                                                                                                        |
| `cargo test -p core-sync --test contract` (core)                                                  | 6 tests passed.                                                                                                                                                                                                                                                                                                         |
| `go test ./...` (server)                                                                          | ok; the harness run below exercised the new endpoint live.                                                                                                                                                                                                                                                              |
| `android/build-debug.ps1`                                                                         | APK 265,232,762 bytes; 3m32s for the first build and 2m36s for the final rebuild with the restore fix.                                                                                                                                                                                                                  |
| `node e2e/android/platform.mjs`                                                                   | 8 steps passed: capabilities, first-run setup, notifications, immediate lock and credential unlock, 30-second grace (5 s stays open, 35 s locks), process death stays locked, SAF export (2,851 bytes), state restoration.                                                                                              |
| `node e2e/android/sync.mjs`                                                                       | 7 steps passed: sign-in and enable, queue survives process death (pending 1 → 0 because the launch run pushed it, harness 45 → 46), forced worker push (46 → 47), idempotent second run, failure notification.                                                                                                          |
| `node e2e/android/restore.mjs`                                                                    | 9 steps passed: two devices enrolled, the first restore waits for authorization, the retry restores and selects the ledger (`ledgerEnabled` true), both sides edit, the conflict resolves with Keep local, and device A converges on `Device B update` / `25.50` while Android reports no pending changes or conflicts. |
| `device_a` host check                                                                             | A second device restored the ledger (pending authorization first, then `Host A lunch` / `25.50`), and a concurrent edit surfaced as a conflict on the later puller, which kept its local value; the other device then pulled the same value.                                                                            |
| `pnpm e2e` (desktop)                                                                              | 11 steps passed against the rebuilt desktop application with a fresh data directory (setup, currencies, entry, search, edit/delete/recover, reports, settings and rates, shortcuts and dialogs, Chinese composition, sync screen states).                                                                               |

### Emulator checks

The platform runner granted the notification permission through the system
dialog, enabled the lock, left and reopened the task immediately (locked),
unlocked with the device credential, set the grace to 30 seconds, and checked a
5-second return (no prompt) and a 35-second return (locked). It then
force-stopped the process and confirmed the relaunched application showed the
lock screen before any ledger was opened. The sync runner forces the scheduled
worker when nothing runs on its own; the launch run pushed the queued entry in
this run, which the runner records instead of treating as a queue loss. The restore runner used the host helper as the first device:
the cleared Android install signed in as a second device, saw the ledger but was
told to wait, and restored it after the helper synced. Each side then edited the
entry once; the older revision surfaced as a conflict on Android because the
other device's edit arrived after Android had pushed its own, and keeping the
local value converged both devices.

### Observations

- The scheduled work can run at launch and drain a queued change on the
  emulator. The process-death step therefore asserts the entry is not lost
  (still queued or pushed by the launch run) and records a fresh entry for the
  forced worker path.
- The Playwright Android driver repeatedly reported no WebView page for the
  full 120 seconds right after a data clear while the DevTools socket was
  present; the platform, sync, and restore runners each hit this at least once.
  The helper now matches the listed WebView to the running application process
  instead of trusting any socket for the package; after that change the sync and
  restore runs attached on the first attempt, and the platform run passed on its
  rerun.
- Replay cost is linear in the retained operation log; the harness ledgers hold
  fewer than 50 operations, so large-ledger restore time is not measured.
- The retry after a pending authorization needed an explicit navigation callback
  on the retry path; the emulator run exposed this and the shipped build fixes
  it.
- The emulator reported validated network connectivity during these runs, and
  scheduled work ran on launch and when the app went to the background; the
  runner still forces the job when nothing runs on its own.

### Not verified in this environment

- **Physical devices and other Android versions:** only the API 36 x86_64
  emulator; the minimum SDK is 24.
- **Fingerprint and face prompts:** the emulator has no enrolled biometric, so
  only the device-credential fallback was exercised. Windows Hello was excluded
  from scope.
- **Snapshot restore:** restore replays the operation log only; snapshot
  upload/download and large-ledger replay time are not implemented or measured.
- **Restore edge cases:** process death during a restore, several simultaneous
  conflicts, and revoking the restored device are not exercised.
- **TalkBack, 10k performance, signed AAB, device matrix:** deferred then to
  P4.5; the Phase 4.5 section below records those runs.

## Phase 4.5 Android validation (2026-12-08)

### Environment

| Item      | Value                                                                                                            |
| --------- | ---------------------------------------------------------------------------------------------------------------- |
| Date      | 2026-12-08                                                                                                       |
| Host      | Windows 10 Pro 10.0.19045, `x86_64-pc-windows-msvc`                                                              |
| Node      | 22.23.2 (the repository asks for 24), pnpm 11.18.0                                                               |
| Rust      | 1.97.1                                                                                                           |
| Tauri     | 2.12.7                                                                                                           |
| Toolchain | Android SDK 36, NDK 27.2.12479018, JDK 21, MSVC 14.44 through Visual Studio Build Tools 2022                     |
| API 36    | `bluewhale-api36`, Android 16, 1080x2400 at 420 dpi, WebView 133.0.6943.137, x86_64                              |
| API 29    | `bluewhale-api29`, Android 10, 1080x1920 at 420 dpi, system WebView upgraded from 74.0 to 133.0.6943.137, x86_64 |
| TalkBack  | 16.0 (`com.google.android.marvin.talkback`)                                                                      |
| Server    | local harness on `127.0.0.1:18080` over PostgreSQL 17.7                                                          |

### Commands and results

| Command                                                     | Result                                                            |
| ----------------------------------------------------------- | ----------------------------------------------------------------- |
| `pnpm format`, `pnpm lint`, `pnpm typecheck`                | Clean.                                                            |
| `pnpm test`                                                 | 101 tests passed.                                                 |
| `cargo fmt --all --check`                                   | Clean.                                                            |
| `cargo clippy -p clients-ipc --all-targets -- -D warnings`  | Clean; the linker's missing OpenSSL PDB is not a clippy finding.  |
| `cargo test -p clients-ipc`                                 | 24 tests passed, including the bindings drift test.               |
| `pwsh -File android/build-debug.ps1`                        | x86_64 debug APK, 265,540,026 bytes.                              |
| `node e2e/android/perf.mjs` (API 36)                        | 7 steps passed.                                                   |
| `node e2e/android/accessibility.mjs` (API 36)               | 12 steps passed; setup and 12 screens with 0 axe findings.        |
| `node e2e/android/localization.mjs` (API 36)                | 6 steps passed; setup and 12 screens clean.                       |
| `node e2e/android/matrix.mjs` (API 36)                      | 6 steps passed across four display and language combinations.     |
| `node e2e/android/run.mjs --serial emulator-5554` (API 29)  | 12 steps passed.                                                  |
| `node e2e/android/platform.mjs --serial emulator-5554`      | 8 steps passed.                                                   |
| `node e2e/android/sync.mjs --serial emulator-5554`          | 7 steps passed against the harness.                               |
| `pwsh -File android/build-release.ps1`                      | Signed AAB, 16,043,803 bytes; `jarsigner` reports `jar verified`. |
| `bundletool build-apks --mode=universal` then `adb install` | Universal APK, 32,645,806 bytes, installed on API 36.             |
| `node e2e/android/run.mjs --serial emulator-5556` (release) | 11 steps passed; the file check is skipped on a release build.    |

### 10,000 entries

`perf.mjs` clears the data, creates a ledger, calls the debug-only
`debug_seed_transactions` command for 10,000 synthetic entries, and measures the
screens a user waits for:

| Step                                | Observed  | Budget |
| ----------------------------------- | --------- | ------ |
| Seeding 10,000 entries              | 26,705 ms | 180 s  |
| Cold start to the dashboard heading | 2,812 ms  | —      |
| `am start -W` first frame           | 1,674 ms  | —      |
| Dashboard after its query settles   | 2,144 ms  | 8 s    |
| Transaction list, first page        | 1,572 ms  | 8 s    |
| Search over 10,000 entries          | 1,560 ms  | 8 s    |
| Clearing the filters                | 494 ms    | —      |
| Show more                           | 262 ms    | 4 s    |
| PSS after the run                   | 161 MB    | 600 MB |

- The dashboard rendered 622 transaction rows in a 4,836 px page. The list query
  still returns every entry and the interface pages at 100 rows, so the measured
  latency stays inside the budgets without a server-side limit or a total count.
- The seeding command exists only in debug builds: a release build compiles no
  seeding code and answers `errors.debug_only`.
- The 26.7 s seed time is a per-row insert path rather than a bulk loader; it
  costs the check, not the product.

### Accessibility

- Every screen the runners reach (setup, overview, transactions, a new entry,
  reports, settings, sync, recovery, and the ledger list) was scanned with axe
  for WCAG 2.0 A and AA: 0 findings across setup and 12 screens.
- The structural pass found one `h1` per screen, no skipped heading levels, no
  duplicate ids, no image without alternative text, no interactive element
  without an accessible name, a `main` landmark, and a `lang` attribute:
  0 problems.
- With TalkBack enabled, `dumpsys accessibility` reported the service bound and
  `uiautomator` dumped a WebView tree of 67 nodes that mixes Chinese and English
  labels and exposes the "Main navigation" landmark, so the web content is
  reachable through the accessibility tree.
- Logcat produced no TalkBack speech while the runner swiped, so the spoken
  output is not asserted; see the unverified list. The runner restores the
  previous accessibility settings afterwards.

### Localization

- The run switched the interface to Simplified Chinese, completed first-run
  setup (the default account "现金" and the seeded categories follow the
  language), and audited every screen: 0 axe findings, no horizontal overflow,
  no text outside its container, and no English left untranslated outside the
  allowlist (currency codes, the product name, seeded memos, `UTC`, region and
  city identifiers, file paths, UUIDs, URLs, and language names).
- Formats follow the language: dates read "2026年1月5日", amounts "−12.50 CNY",
  the month heading "2026年1月", and the sync line "上次同步" and "从未".
- Switching back to English through Settings restored `lang="en"` and English
  labels.
- The audit found one real defect: Settings listed desktop keyboard shortcuts
  (`Alt+H`, `Alt+T`, and so on) on a touch device without a keyboard. The
  section now renders only when `(pointer: fine)` matches; the interface tests
  cover the setting and the emulator run confirms the section is gone.

### Display matrix

`matrix.mjs` set 720x1600 at 320 dpi (360 dp) and rotated the display, giving
four combinations of portrait and landscape with English and Simplified
Chinese. In each one it restarted the application and audited the overview,
transactions, a new entry, reports, settings, and the sync screen: 0 overflow,
0 out-of-bounds elements, 0 oversized controls, and no serious or critical axe
findings at 360x800 and 800x360. The runner restored 1080x2400 at 420 dpi and
asserted the restore.

### Android 10

- The API 29 image ships WebView 74, below the Chromium 111 the interface's
  styling needs. The runner installed the Play-signed `TrichromeLibrary` and
  then the WebView 133 pulled from the API 36 image (signature
  `CN=webview,OU=Android,O=Google Inc.`), which is what a Play update does on a
  real device; `dumpsys webviewupdate` then reported 133.
- The offline flows passed (cold start 1,532 ms, warm start 1,081 ms), as did
  the platform checks (notifications, lock with the device credential, the 30 s
  grace period, the lock surviving process death, the SAF export, and state
  restore) and the harness-backed sync (queue across process death, forced
  worker, idempotent second run, failure notification).
- Two runner assumptions came from Android 13 and above: the notification
  permission is now requested only at API 33 or higher, and the `jobscheduler`
  dump reports a different namespace at API 29, so the runners read the
  namespace from the dump instead of assuming the package name.

### Signed bundle

- The bundle is signed with a key created outside the repository
  (`~/.bluewhale/upload.jks`, alias `upload`, valid until 2054-04-25,
  certificate SHA-256
  `DA:DF:92:C6:81:2B:47:2B:F6:B5:28:46:66:6D:2D:5E:42:CA:D3:15:5E:84:0A:2F:78:D7:EA:4E:21:B8:BA:A9`).
  It is a local internal-testing key, not a Play upload key, and the passwords
  stay in the properties file outside the repository.
- The first signed bundle crashed at startup with
  `NoSuchMethodException: androidx.work.impl.WorkDatabase_Impl.<init>`: R8 kept
  the Room-generated class name but removed the constructor WorkManager reflects
  on. The keep rules now retain the generated database classes and the
  `ListenableWorker` constructor, and the rebuilt bundle starts.
- The rebuilt bundle's flows pass on the release install (cold start 589 ms,
  warm start 443 ms), so the minified build is exercised rather than the debug
  one. The R8 mapping is written under
  `app/build/outputs/mapping/universalRelease/`.
- `java.util.Properties` reads a backslash as an escape, so a Windows path in
  the signing properties fails to load; the initializer writes forward slashes.

### Observations

- Building the release library on Windows needs MSVC for host build scripts and
  MSYS2's Perl for the Android OpenSSL configuration. The scripts import a
  `vcvars64.bat` environment from `BLUEWHALE_BUILD_ENV` and set
  `OPENSSL_SRC_PERL` for the cross-compiled library.
- The interface build and both release libraries took about 30 minutes on this
  machine; the bundle step took another 1-2 minutes once the libraries existed.
- The emulator's WebView tree mixes languages in the TalkBack dump because the
  runner left seeded Chinese memos in a mostly English interface; the labels
  themselves are localized.

### Not verified in this environment

- **Physical devices:** every run is an emulator.
- **Android releases 24-28 and 30-35:** the minimum SDK is 24, and only API 29
  and API 36 were exercised.
- **TalkBack speech:** the service is bound and the tree is correct, but no
  spoken announcement was captured; a screen-reader review by a person is still
  to do.
- **Play signing:** the Play upload key, Play App Signing, and an upgrade across
  signing keys are not covered; the bundle is signed with a local key.
- **Split delivery:** only `bundletool --mode=universal` was installed; the
  device-targeted split set was not exercised.
- **Restore on Android 10:** `restore.mjs` was not run at API 29.
