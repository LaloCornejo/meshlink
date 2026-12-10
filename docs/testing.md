# Hardware test checklist

Updated after the first successful iPhone test on 2026-12-10.

Run this before adding more features. It covers the paths that have never
executed on real devices.

## 1. Prerequisites

- xtool is installed (`/usr/local/bin/xtool`).
- `xtool setup` has completed the Apple ID sign-in and SDK download.
- The iPhone runs iOS 26 or newer and is trusted by the Mac.
- The Mac and the iPhone are on the same Wi-Fi network.
- The Mac app's firewall allows TCP 47800 and UDP 47801.

## 2. Build the phone app

```sh
cd apple/xtool
xtool devices
xtool dev run -u 00008120-00164C2002A2201E
```

The first run may ask to revoke old Apple Development certificates. Approve it.
The free-team signature expires after seven days; re-run the command.

Accept the Local Network and Camera prompts on the phone.

## 3. Start the Mac target

Use the built daemon at `~/bin/meshlinkd`:

```sh
~/bin/meshlinkd target --name "Mac" --port 47800
```

Pair in another terminal, using the Tailscale address or the LAN address:

```sh
~/bin/meshlinkd pair --yes --name "Mac" --port 47802 --target-port 47800 --host 100.105.192.59
```

Sign the daemon and add it to the firewall once:

```sh
codesign --force --sign - ~/bin/meshlinkd
sudo /usr/libexec/ApplicationFirewall/socketfilterfw --add ~/bin/meshlinkd
sudo /usr/libexec/ApplicationFirewall/socketfilterfw --unblockapp ~/bin/meshlinkd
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
- Windows input is compile-checked, not run.
- Clipboard is hard to verify on Apple devices because Universal Clipboard
  already syncs it. The probe validates the app-level path.
- Free-team builds expire weekly.

## 9. What to capture on failure

- The phone's on-screen error.
- `meshlinkd` output from the Mac or PC.
- The exact step and time.
- `cargo run -p meshlinkd -- doctor` output.
