# meshlink Windows client (GPUI)

Native Rust Cargo app for Windows, built on [GPUI](https://github.com/zed-industries/gpui).
It replaces the Tauri webview shell.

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

- Startup Run-key state is refreshed by a watcher thread instead of being cached for the whole process.
- Authentication and pairing listeners rate-limit failed peers with exponential backoff.
- `meshlinkd edge --edge` accepts only `left`, `right`, `top`, or `bottom`; the arrangement canvas
  resolves all four edges including bottom.
- Dev scripts that schedule tasks must unregister the task after each run.

## Not yet ported from the Tauri shell

- The in-window Mac screen viewer (`video-frame` output) is skipped by the engine pump for now.
- Clipboard sync and screen commands remain driven by the edge process; there are no dedicated UI buttons, matching the automatic Tauri workflow.
