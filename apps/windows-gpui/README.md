# meshlink Windows client (GPUI)

Native Rust Cargo app for Windows, built on [GPUI](https://github.com/zed-industries/gpui).
It replaces the former Tauri webview shell.

## Build

On the Windows PC:

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows-gpui\build.ps1
```

This builds `meshlinkd.exe` (workspace) and `meshlink.exe` (this crate), then runs
the NSIS script in `installer\meshlink.nsi` if `makensis.exe` is available.
Outputs:

- `apps\windows-gpui\target\release\meshlink.exe`
- `apps\windows-gpui\dist\meshlink_0.1.0_x64-setup.exe`

The installer is unsigned until a code-signing certificate is configured, so
SmartScreen warns on first run.

## Runtime

- The app starts `meshlinkd.exe` beside the executable. `MESHLINKD_BIN` overrides it.
- Data: `%APPDATA%\meshlink\meshlink\data` (`peers.json`, `target.json`, `gui-layout.json`,
  `ui-prefs.json`, `meshlink.log`).
- Closing the window hides it to the tray; `--minimized` starts hidden for login.
- Logs persist in `meshlink.log` (rotated to `meshlink.log.old` above 5 MB). A panic hook writes
  panic messages and source locations to the same file.
- The NSIS uninstaller deletes the `HKCU\...\Run` value and offers to remove app data.

## Audit changes

- The launch-at-login toggle reads the Run key once at startup and writes it directly through the Windows registry API when toggled.
- Authentication and pairing listeners rate-limit failed peers with exponential backoff.
- `meshlinkd edge --edge` accepts only `left`, `right`, `top`, or `bottom`; the arrangement canvas
  resolves all four edges including bottom.
- Dev scripts that schedule tasks must unregister the task after each run.

## Shell notes

- Clipboard sync and screen commands remain driven by the edge process; there are no dedicated UI buttons.
