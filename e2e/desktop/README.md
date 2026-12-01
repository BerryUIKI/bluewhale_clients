# Desktop end-to-end checks

Playwright over CDP drives the real Windows application: the runner starts the
debug build with a fresh data directory and a remote debugging port, connects
to the WebView2 endpoint, and walks the offline flows.

## Running

```text
pnpm --filter @bluewhale/ui build
pnpm --filter @bluewhale/desktop build:debug
pnpm e2e
```

The suite covers first-run setup, accounts in another currency, expense and
income entry, search and filters, editing, soft deletion and recovery, reports,
settings with a manual exchange rate, keyboard shortcuts, dialog keyboard
handling, Chinese composition input through CDP, and an axe scan (`wcag2a` and
`wcag2aa`, failing on serious or critical findings) on the main screens.

Sync is not part of this suite: it needs a server. Its runtime tests and the
local server harness in the private server repository cover it.

`pnpm e2e:perf` seeds a large synthetic ledger (10,000 entries by default) with
`cargo run -p clients-runtime --example seed_ledger`, then measures startup,
the first list render, search, and "show more". It runs on Windows and needs the
same native build environment as the cargo workspace.

Failures save screenshots to `e2e/desktop/artifacts/` (gitignored) and exit
with a non-zero status.

## CI note

The suite is not part of the hosted Windows CI job. On that image the
application starts (four to six WebView2 processes appear) but the DevTools
endpoint never opens, with or without an explicit user-data directory in
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`. The local run recorded in
`docs/verification.md` used WebView2 136; the hosted image reports 157 and 158.
Running this suite in CI needs either a runner whose WebView2 accepts the
debugging arguments or a launcher that sets the WebView2 environment
explicitly.
