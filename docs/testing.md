# Hardware test checklist

Run this before adding more features. It covers the paths that have never
executed on real devices.

## 1. Prerequisites

- Xcode has the iOS 26.2 platform installed
  (`Xcode > Settings > Components`, or `xcodebuild -downloadPlatform iOS`).
- The iPhone runs iOS 26 or newer and is paired with the Mac.
- The Mac and the iPhone are on the same Wi-Fi network.
- The Mac app's firewall allows TCP 47800 and UDP 47801.

## 2. Build the phone app

```sh
cd apple
xcodegen generate
open Meshlink.xcodeproj
```

1. Select the Meshlink target.
2. Signing & Capabilities: team `SPA9QXLP7L`.
3. Select the iPhone and press Run.
4. Accept the Local Network and Camera prompts.

A free team expires after seven days.

## 3. Start the Mac target

Either use the desktop app:

```sh
cargo build -p meshlinkd
cd apps/desktop
npm run tauri dev
```

Or use the terminal:

```sh
cargo run -p meshlinkd -- target --name "Mac" --port 47800
```

Pair from the app (Pair a device) or:

```sh
cargo run -p meshlinkd -- pair --name "Mac" --port 47802 --target-port 47800
```

## 4. Pair

1. Phone: `+`, scan the QR.
2. Compare the six digits.
3. Phone: Codes match. Terminal: Enter.
4. Expect a paired device on both sides.

## 5. Trackpad and keyboard

| Test | Expected |
|---|---|
| One-finger drag | Cursor follows |
| Tap | Left click |
| Two-finger drag | Scroll |
| Two-finger tap | Right click |
| Long press then drag | Drag and drop |
| Shift then A | Uppercase A |
| Command then C | Copy |
| Text sheet | Types the text into a focused field |
| Hardware keyboard | Types and shortcuts work |

## 6. Clipboard and files

1. Copy text on the phone, tap Send clipboard, paste on the Mac.
2. Copy text on the Mac, tap Get clipboard, paste on the phone.
3. Send a small file. Expect `~/Downloads/meshlink/<name>` with the same SHA-256.

## 7. Windows target

On the PC:

```powershell
cargo build --release -p meshlinkd
.\\target\\release\\meshlinkd.exe target --name "PC"
```

Pair with the phone the same way. Expect pointer, click, scroll, typing, and
shortcuts. Elevated windows will not accept input. The UAC desktop is out of
scope.

## 8. Known limits

- iPhone and iPad cannot be targets.
- Screen view has no in-app viewer yet.
- Edge switching is not built.
- Windows H.264 capture is not wired; MJPEG works through the probe.
- Free-team builds expire weekly.

## 9. What to capture on failure

- The phone's on-screen error.
- `meshlinkd` output from the Mac or PC.
- The exact step and time.
- `cargo run -p meshlinkd -- doctor` output.
