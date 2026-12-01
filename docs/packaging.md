# Windows packaging

The desktop application is packaged with the Tauri bundler into an MSI (WiX)
and an NSIS installer. Both are **unsigned**: the project has no code-signing
certificate yet, so Windows SmartScreen and enterprise policy will warn about
unknown publishers.

## Building

```text
pnpm install
pnpm build
```

`pnpm build` runs the interface build and then `tauri build` with the release
profile (LTO, code-size optimization). The Tauri CLI downloads the WiX and NSIS
tools on first use.

| Artifact | Path                                                       |
| -------- | ---------------------------------------------------------- |
| MSI      | `target/release/bundle/msi/Bluewhale_0.1.0_x64_en-US.msi`  |
| NSIS     | `target/release/bundle/nsis/Bluewhale_0.1.0_x64-setup.exe` |

The `Windows installers` workflow builds the same artifacts on demand
(`workflow_dispatch`) or for `v*` tags, prints each Authenticode status, writes
`SHA256SUMS.txt`, and uploads everything as an artifact.

## Verifying a download

```powershell
Get-FileHash .\Bluewhale_0.1.0_x64-setup.exe -Algorithm SHA256
Get-AuthenticodeSignature .\Bluewhale_0.1.0_x64-setup.exe
```

The hash must match `SHA256SUMS.txt`; the signature status is `NotSigned` for
the current builds.

## Installing and removing

- NSIS installs for the current user under `%LOCALAPPDATA%\Bluewhale` (the
  recorded run used `C:\Users\<user>\AppData\Local\Bluewhale`). Silent install:
  `Bluewhale_0.1.0_x64-setup.exe /S`. Uninstall through `uninstall.exe` or
  _Apps & features_.
- MSI installs for all users; `msiexec /i` needs an elevated shell. A silent
  install from a non-elevated session fails with 1603 and the log records
  `Installation UI level is silent, no credential elevation is possible`. Use an
  elevated terminal or _Run as administrator_ for the MSI.
- Uninstalling removes the application files. Ledger data lives outside the
  install directory, under `%APPDATA%\com.berryui.bluewhale` unless
  `BLUEWHALE_DATA_DIR` points elsewhere, and is **not** removed by the
  uninstaller.

Upgrade testing is deferred until the first release version; the bundle
identifier and upgrade code stay stable, so a newer build with a higher version
will upgrade an existing install.

## Signing

When a certificate is available, add a `bundle.windows` section to
`desktop/src-tauri/tauri.conf.json` with `certificateThumbprint` (or a
`signCommand` for a cloud signing service), and set `bundle.createUpdaterArtifacts`
only if an updater is added later. No other change is needed; the workflow
already prints the signature status of every artifact.
