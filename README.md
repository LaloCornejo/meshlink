# meshlink

Share one keyboard and one mouse across a Mac, a Windows PC, an iPhone, and an
iPad. Direct peer-to-peer on the local network. No account, no cloud.

Codename: `meshlink`. Brand name comes before release.

## Status

Working prototype, 2026-12-11.

- iPhone 15 on iOS 27.3 controls a Mac and a Windows PC over LAN or Tailscale.
- Pairing with a scanned QR and a six-digit SAS.
- Trackpad, clicks, scroll, on-screen keyboard, hardware keyboard, and file transfer.
- Sealed control frames and UDP input, with a 5 s keepalive and idle-sleep guard.
- The iOS app builds with xtool.
- The SwiftUI Mac app is the Mac target: WebSocket control, sealed UDP input,
  CGEvent injection, clipboard, file transfer, QR pairing, launch at login,
  and the freeform edge arrangement canvas.
- The Mac app ships as a signed DMG. A local code-signing identity keeps TCC
  grants across rebuilds.
- The PC target runs the Rust `meshlinkd`; Rust ships on Windows.

Edge switching works both ways between the Mac and the PC. Pointer, clicks,
keyboard, scroll, cursor hiding, and return are verified. The Windows side uses
low-level hooks and must run in the interactive desktop session. The Windows
GUI lives in `apps/windows/` with clipboard, files, and the screen viewer.
Both apps can launch at login. See `PLAN.md`.

## Layout

```
crates/            Rust workspace: protocol, crypto, net, input, capture
apps/windows-gpui/ native Rust GPUI Windows client: tray, pairing, arrangement canvas
apps/windows/      legacy Tauri v2 Windows client
apps/desktop/      legacy Tauri v2 shell
apple/             Swift package: MeshlinkKit, iOS app, native Mac app, probes
apple/mac/         SwiftUI Mac client: arrangement canvas, discovery
docs/              protocol, pairing, ADRs
tools/probe/       transport probe
```

## Requirements

- Rust 1.93 or newer (pinned in `rust-toolchain.toml`)
- Xcode 26.2 or newer, Swift 6.2
- Node 20 or newer for the desktop shell
- macOS 15 or newer, iOS 26 or newer
- Windows 10 1903 or newer with WebView2

## Build and test

Rust:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Swift:

```sh
swift test --package-path apple
```

Mac app:

```sh
cd apple/mac
xcodegen generate
xcodebuild -project MeshlinkMac.xcodeproj -scheme MeshlinkMac -configuration Debug build
```

The Mac app is ad-hoc signed because the free-team certificate expires weekly.
XcodeGen regenerates `Support/Info.plist` and the project; both are ignored.

Install the app once, then grant Accessibility to the installed copy:

```sh
ditto <build>/meshlink.app /Applications/meshlink.app
open /Applications/meshlink.app
```

Click the Accessibility row in the app. The first run imports the old Rust
identity and peer store, so an already-paired phone keeps working. A rebuild
changes the ad-hoc signature; grant Accessibility again.

Desktop icon, when the artwork changes:

```sh
swift tools/icon/make_icon.swift apps/desktop/app-icon.png
cd apps/desktop && npx tauri icon ./app-icon.png
```

## Run the M0 probe

Terminal 1, target:

```sh
cargo run -p meshlinkd -- serve --name "Mac Target"
```

Terminal 2, find it:

```sh
cargo run -p meshlink-probe -- browse --seconds 5
```

Terminal 2, round trip:

```sh
cargo run -p meshlink-probe -- echo --url ws://127.0.0.1:47800
```

Swift client:

```sh
swift run --package-path apple meshlink-swift-probe browse --seconds 5
swift run --package-path apple meshlink-swift-probe echo --url ws://127.0.0.1:47800
```

## Pair a device (M1a)

Terminal 1, target:

```sh
cargo run -p meshlinkd -- pair --name "Mac"
```

Scan the printed QR with the iPhone app. In the simulator, copy the
`meshlink://pair?...` link and use "Paste a pairing link".

Automated check on one machine:

```sh
cargo run -p meshlinkd -- pair --yes --host 127.0.0.1 --port 47810
cargo run -p meshlink-probe -- pair --link "meshlink://pair?..." --yes
```

## Screen view (M6a)

```sh
cargo run -p meshlink-probe -- view --frames 3 --out /tmp/meshlink-frames
```

The target needs Screen Recording permission. The probe saves JPEG frames and
prints their size. The Mac and Windows viewers can select a display when the
target reports more than one.

Hardware H.264, which needs ffmpeg with `h264_videotoolbox`:

```sh
cargo run -p meshlink-probe -- view --codec h264 --seconds 6 --out /tmp/meshlink-h264
ffprobe /tmp/meshlink-h264/stream.h264
```

The probe has no viewer. The Mac, Windows, and iOS apps show the live view.

## Clipboard and files (M5)

```sh
cargo run -p meshlink-probe -- clipboard --text "hello from the phone"
cargo run -p meshlink-probe -- clipboard --get
cargo run -p meshlink-probe -- file --path ./Cargo.toml
```

Incoming files land in `~/Downloads/meshlink`. The target verifies SHA-256
before it reports success. On iPhone, the remote screen has a menu with
Send clipboard, Get clipboard, and Send file.

## Testing

See `docs/testing.md` for the hardware checklist for the phone and the PC.

## Windows target (M3)

Build on the PC with the MSVC toolchain:

```powershell
cargo build --release -p meshlinkd
.\target\release\meshlinkd.exe target --name "PC"
```

To pair, run this on the PC and scan the QR from the phone:

```powershell
.\target\release\meshlinkd.exe pair --name "PC" --port 47802 --target-port 47800
```

Input uses `SendInput` with per-monitor DPI awareness. The app cannot inject
into elevated windows because of UIPI. The UAC desktop is out of scope.

## Windows client

`apps/windows-gpui/` is the product Windows shell: a native Rust Cargo app built
on GPUI (Zed's UI framework). It has a tray icon, close-to-tray, target and edge
control, styled QR pairing with the meshlink icon, controller pairing, real
`EnumDisplayMonitors` display plates, and the freeform arrangement canvas. It
does not need WebView2 or the Tauri runtime.

Build the release binary and NSIS installer on the PC:

```powershell
powershell -ExecutionPolicy Bypass -File apps\windows-gpui\build.ps1
```

The app starts `meshlinkd.exe` as a sidecar without a console. `MESHLINKD_BIN`
overrides the engine path. The pairing listener uses port 47802 so the target
keeps running on 47800. Logs persist to `%APPDATA%\meshlink\meshlink\data\meshlink.log`.
The installer is unsigned until a code-signing certificate is configured, so
SmartScreen warns on first launch. `apps/windows/` remains the legacy Tauri shell.

## macOS client

`apple/mac/` is the SwiftUI Mac app. It is both target and controller.

Build, install, and relaunch with the local signing identity:

```sh
./apple/mac/scripts/build-install.sh
```

Package a drag-to-Applications DMG:

```sh
./apple/mac/scripts/package-dmg.sh
```

The DMG lands in `apple/mac/dist/`. See `docs/mac-signing.md` for the local
code-signing certificate. The stable identity keeps Accessibility and Screen
Recording grants across rebuilds. `docs/release-checklist.md` covers a clean
install on both platforms.

## macOS input (M2)

Grant Accessibility to the process that runs `meshlinkd`. During development the
terminal usually inherits the grant. Check with:

```sh
cargo run -p meshlinkd -- doctor
```

Start the target and send a pointer sweep plus text:

```sh
cargo run -p meshlinkd -- target --name "Mac"
cargo run -p meshlink-probe -- input --sweep --text "meshlink"
```

Input data is a sealed 36-byte UDP datagram: 20-byte header, 16-byte tag.

On the phone: pair a target, tap Connect, then Open remote. The top area is the
trackpad. The bottom area is the keyboard with sticky modifiers. A hardware
keyboard works too. The toolbar has a text sheet for languages and emoji.

## Reconnect and sealed control (M1b)

Start the target after pairing:

```sh
cargo run -p meshlinkd -- target --name "Mac"
```

Prove the sealed session on the command line:

```sh
cargo run -p meshlink-probe -- session --pings 5
```

Expected: `authenticated`, five pongs around 1–3 ms, and a lease grant.

In the iOS app, open a paired device and tap Connect. The screen shows
"Sealed session" with the round-trip time.

## iOS app with xtool

This Intel Mac cannot run Xcode 27, and the iPhone runs iOS 27.3. Use xtool:

```sh
cd apple/xtool
xtool setup          # once: Apple ID, 2FA, Darwin SDK
xtool devices
xtool dev run -u <iphone-udid>
```

The xtool project uses `MeshlinkKit` from `apple/` and the app sources in
`apple/xtool/Sources/Meshlink`.

Pairing works over LAN or Tailscale. The app carries a development ATS
exception for `ws://` (`NSAllowsArbitraryLoads`); replace it with a scoped
exception before release.

The macOS firewall must allow the daemon. Sign it ad-hoc so the rule sticks:

```sh
codesign --force --sign - ~/bin/meshlinkd
sudo /usr/libexec/ApplicationFirewall/socketfilterfw --add ~/bin/meshlinkd
sudo /usr/libexec/ApplicationFirewall/socketfilterfw --unblockapp ~/bin/meshlinkd
```

Free-team signatures expire after seven days. Re-run `xtool dev run`.

Generate the Xcode project after installing XcodeGen (brew or the GitHub release):

```sh
cd apple && xcodegen generate
open Meshlink.xcodeproj
```

## Design rules

- LAN only in 1.0. A `Transport` trait keeps room for AWDL, BLE, and hotspot.
- Apple mobile devices are controllers only. iOS does not allow system input
  injection by third-party apps.
- Never inject input while a target is locked.
- Release every key and button when a lease ends.
- Motion never waits in a queue.

## Documents

- `PLAN.md` — scope, milestones, risks
- `docs/protocol.md` — wire format
- `docs/pairing.md` — cloud, camera, SAS
- `docs/adr/` — decisions
