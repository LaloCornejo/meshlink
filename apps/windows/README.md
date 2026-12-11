# meshlink Windows client

The Windows shell for meshlink. It is a Tauri v2 app with a React frontend
that supervises the Rust `meshlinkd.exe` engine. It runs in the normal
interactive desktop session, owns the tray icon, and keeps the target alive
when the window closes.

## What it does

- Starts and stops the target from the tray or the window.
- Shows this PC's identity, target state, and the real Windows monitors.
- Pairs a Mac, iPhone, or iPad by showing a `meshlink://pair` QR code and link.
- Pairs this PC as a controller by accepting the Mac's pairing link.
- Displays the six-digit SAS before either side confirms.
- Arranges the PC monitors and the paired Mac on a freeform canvas.
- Starts `meshlinkd edge` on the left or right desktop edge.
- Stops edge control by asking the engine to release held keys and buttons
  before the process exits.
- Closes to the tray. Quit is in the tray menu.
- Starts the engine without a console window.

The frontend never injects input. All input timing stays in `meshlinkd`.

## Requirements

- Windows 10 1903 or newer, or Windows 11.
- WebView2. The NSIS installer downloads the bootstrapper when it is missing.
- Rust with the MSVC toolchain, `rustup target add x86_64-pc-windows-msvc`.
- Node.js 20 or newer.
- Visual Studio Build Tools with the C++ workload for the MSVC linker.
- A normal interactive login. Do not run the app from a service or session 0;
  Windows blocks input injection there.

## Build the installer

From the repository root on the PC:

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows\build.ps1
```

The script:

1. Builds `target\release\meshlinkd.exe`.
2. Stages it as `src-tauri\bin\meshlinkd.exe` and
   `src-tauri\bin\meshlinkd-x86_64-pc-windows-msvc.exe`.
3. Runs `npm ci` and `npm run build`.
4. Runs `npx tauri build --bundles nsis`.

Outputs:

```text
apps\windows\src-tauri\target\release\meshlink.exe
apps\windows\src-tauri\target\release\bundle\nsis\meshlink_0.1.0_x64-setup.exe
```

For a portable build with no installer:

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows\build.ps1 -NoInstaller
```

The portable app needs `meshlinkd.exe` next to `meshlink.exe`. The script
copies it.

## Run from source

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows\dev.ps1
```

The script builds a debug engine, stages the sidecar, installs frontend
packages when `node_modules` is missing, and runs `tauri dev`.

If the engine is already built:

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows\dev.ps1 -SkipEngine
```

Set `MESHLINKD_BIN` to use a specific engine binary.

## First run

1. The app starts the target on TCP 47800 and shows the tray icon.
2. Allow the Windows firewall prompt for private networks. The engine uses
   TCP 47800, TCP 47802 for pairing, and UDP 47801 for input.
3. Close the window. The app stays in the tray.

### PC as target

Use this when the Mac controls the PC.

1. Open `Pair`.
2. Keep `This PC as target`.
3. Select `Show pairing code`.
4. Scan the QR on the Mac, or copy the link and paste it into the Mac app.
5. Compare the six-digit SAS on both screens.
6. Select `Codes match` in this app, then confirm on the Mac.

If the Mac reaches the PC over Tailscale or a second network, set
`Address override` before starting the code.

### PC as controller

Use this when the PC controls the Mac.

1. On the Mac, open its pairing code.
2. In this app, open `Pair`, select `This PC as controller`.
3. Paste the Mac's `meshlink://pair` link.
4. Select `Connect`.
5. Compare the SAS with the Mac, then select `Codes match`.

### Arrange and start edge control

1. Drag monitor plates to match the desk. Drag the Mac plate between them if
   that is where it sits.
2. Select the Mac plate.
3. Choose `Auto`, `Left`, or `Right`. Auto uses the Mac plate position.
4. Select `Start on the left edge` or `Start on the right edge`.

Windows hooks capture at the outer edge of the virtual desktop. The Rust engine
supports left and right only. If the Mac sits between two PC displays, choose
the outer side that faces it and use the manual side control.

The Mac plate shows `Paired target` when this PC can drive it. It shows
`Paired controller` when the Mac drives this PC.

## Tray

The tray menu has Open, Start/Stop target, Start/Stop edge control, and Quit.
The edge item is disabled until a Mac target is paired. Closing the window
hides it; it does not stop the engine.

## Permissions and limits

- Windows input injection needs no permission prompt.
- UIPI blocks input to elevated windows and the UAC desktop.
- Run the app at the same integrity level as the windows you control.
- The target must run in the interactive desktop session for hooks and
  `SendInput` to work.

## Troubleshooting

- `meshlinkd.exe was not found`: run `build.ps1` or `dev.ps1`. The engine must
  sit next to `meshlink.exe` or in `src-tauri\bin`. `MESHLINKD_BIN` also works.
- `bind tcp 47800`: another meshlinkd or another copy of the app already owns
  the port. Quit the other copy from its tray, then start again.
- Pairing link connects but the session fails: confirm TCP 47800 and UDP 47801
  are allowed on the private network profile.
- The Mac sees the QR but cannot connect: set `Address override` to the LAN or
  Tailscale address the Mac can reach.
- Input does not reach an elevated window: UIPI blocks it by design. Run the
  target and the controlled app at the same integrity level.
- The installer is unsigned, so Windows SmartScreen may warn on first launch.
  Use `Unblock` or build with a signing certificate before release.
- Do not run two copies of the GUI. The second target fails to bind the control
  port.

## Layout and state

The engine stores identity and peers under:

```text
%APPDATA%\meshlink\meshlink\data
```

The GUI adds `gui-layout.json` in the same directory. The app reads
`peers.json`, `target.json`, and `identity.seed` directly.

## Verify on macOS

The frontend and the Tauri crate build on macOS. The Windows monitor code is
gated and cross-checked separately.

```sh
cd apps/windows
npm ci
npm run build

cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo check
```

The Windows runtime test stays external. A Windows target check needs the MSVC
linker and a Windows host.

## File map

```text
src/                 React UI, canvas, pairing, inspector
src-tauri/src/       Tauri commands, tray, engine supervision, monitors
src-tauri/bin/       staged meshlinkd.exe (ignored)
build.ps1            engine + frontend + NSIS build
dev.ps1              debug engine + tauri dev
```
