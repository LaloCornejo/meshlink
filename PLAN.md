# meshlink — build plan

Status: draft for confirmation
Date: 2026-12-09
Codename: `meshlink`

---

## 1. What we build

One app family that lets nearby machines share one keyboard and one mouse.

- iPhone and iPad send input to a Mac or a PC.
- Mac and PC share input in both directions with edge switching.
- A phone or tablet uses a trackpad area on the top of the screen and a keyboard below it.
- Every pair uses a visual pairing ceremony: a 3D cloud of points that encodes a key. The camera reads it.

Version 1 works on one local network. A routerless mode comes later, behind a transport interface.

### Device matrix

| Device | Controller | Target | Notes |
|---|---|---|---|
| iPhone | yes | no | iOS blocks system input injection |
| iPad | yes | no | same limit |
| Mac | yes | yes | Accessibility permission |
| Windows PC | yes | yes | SendInput, low-level hooks |

"Every device controls every other" holds for Mac and PC as targets. Apple mobile devices are controllers only. This is an OS limit, not a design choice.

---

## 2. Verified constraints

| # | Constraint | Consequence |
|---|---|---|
| C1 | No public iOS API injects input into other apps. | iPhone and iPad cannot be targets. |
| C2 | `MultipeerConnectivity` is deprecated in iOS 26. Apple points to `Network.framework` (TN3213). | Do not build on Multipeer. |
| C3 | `Wi-Fi Aware` exists on iOS 26, iPadOS 26, and Mac Catalyst 26. Windows has no NAN API. | Wi-Fi Aware cannot be the cross-platform routerless path. |
| C4 | The Windows PC has no Wi-Fi and no Bluetooth. | Version 1 needs a LAN or a direct link. Routerless needs added hardware later. |
| C5 | Input injection needs TCC permissions: Accessibility and Screen Recording on macOS. | Onboarding must explain and deep-link to System Settings. |
| C6 | Native apps cannot inject input into macOS secure input fields or the login window, or into Windows elevated windows and the UAC desktop. | Password fields and UAC prompts are explicitly unsupported. |
| C7 | A free Apple team signs for 7 days. | Weekly reinstall during development. A paid account is recommended before daily use. |
| C8 | iOS apps cannot run networking in the background as a controller. | The iPhone app must stay in the foreground while sending input. |

---

## 3. Locked decisions

| Area | Decision |
|---|---|
| Roles | Apple mobile = controller only. Mac and PC = both roles. |
| Transport | WebSocket for control. UDP for pointer motion and media. |
| Discovery | Bonjour/mDNS on the local network. Manual endpoint and QR as fallbacks. |
| Scope 1.0 | Keyboard, mouse, clipboard, file transfer, remote screen view, multi-monitor. |
| Reach | Same LAN only. No internet relay, no accounts. |
| Control model | Session/picker plus trackpad on touch. Edge switching with a layout canvas on desktop. |
| Pairing | Animated particle cloud with an encoded key. Camera scan. QR and 6-digit SAS fallback. |
| Desktop stack | Native SwiftUI Mac app for target and edge control. Rust `meshlinkd` plus a Tauri v2 Windows GUI. |
| Apple stack | SwiftUI, Metal, AVFoundation, CryptoKit, Network.framework. |
| Minimum OS | iOS/iPadOS 26.0. macOS 15.0. Windows 10 1903+ and Windows 11. |
| Distribution | Personal sideload. App Store later. |
| Codename | `meshlink`. Brand chosen before release. |

---

## 4. Architecture

### 4.1 Topology

```
                 mDNS + WS:47800 + UDP:47801
   ┌──────────────┐        ┌──────────────┐        ┌──────────────┐
   │  iPhone      │◄──────►│  Mac         │◄──────►│  Windows PC  │
   │  controller  │        │  both roles  │        │  both roles  │
   └──────────────┘        └──────────────┘        └──────────────┘
                                  ▲
                                  │
                           ┌──────────────┐
                           │  iPad        │
                           │  controller  │
                           └──────────────┘
```

Peers connect directly. Every target listens. Controllers dial outward. No central server.

### 4.2 Discovery

- Service type: `_meshlink._tcp`.
- TXT record: `v=1`, `id=<8 hex>`, `name=<display name>`, `caps=<flags>`.
- Advertise on all interfaces. Browse with `NWBrowser` on Apple and `mdns-sd` on Rust.
- Fallbacks: manual `host:port`, and a QR code that contains an endpoint plus a pairing token.
- Required Info.plist keys: `NSLocalNetworkUsageDescription`, `NSBonjourServices`.
- macOS 15 also shows a Local Network privacy prompt. Handle denial with a clear error.

### 4.3 Control channel

- WebSocket on TCP 47800.
- Before authentication: JSON text frames for versioning and diagnostics.
- After authentication: every frame is a ChaCha20-Poly1305 sealed binary blob. The WebSocket stays plain `ws://`. TLS adds certificate pain on a LAN and no value over AEAD.
- Message types:

```
hello, hello_ok
pair_begin, pair_proof, pair_commit
auth_challenge, auth_response
lease_request, lease_grant, lease_release
display_list, display_changed
key, button, scroll, text
clipboard_offer, clipboard_data
file_offer, file_accept, file_chunk, file_done
ping, pong, error
```

- Key events use HID usage IDs plus a modifier mask. Targets map them to `CGKeyCode` or Windows `VK`.
- Plain text uses Unicode injection, not key codes. This supports any layout and any language.

### 4.4 Input channel

- UDP on port 47801.
- Pointer motion only. Keyboard and buttons stay on the reliable channel.
- 36-byte sealed datagrams per captured sample, up to the device rate.
- Sequence number and timestamp. Drop older packets. Never queue motion.
- Absolute normalized coordinates per display. This avoids drift and handles DPI.
- The target re-renders at 250 Hz and snaps after an idle gap.
- No adaptive throttle. Loss is handled by the replay window.

### 4.5 Media channel

- UDP on port 47801, separate stream ID. H.264 NAL units in 1,200-byte fragments.
- Encoder: VideoToolbox on macOS, Media Foundation on Windows.
- Decoder: VideoToolbox on iOS and macOS. WebCodecs in the Tauri webview, with a native fallback spike.
- Keyframe on request over the control channel. Adaptive bitrate 4–12 Mbps.
- Milestone M6 starts with MJPEG to prove the pipeline, then swaps in H.264.

### 4.6 Cryptography

- Identity: Ed25519 long-term key per device.
- Key agreement: ephemeral X25519 per session, signed by the identity key.
- AEAD: ChaCha20-Poly1305 with a 12-byte counter nonce.
- KDF: HKDF-SHA256.
- Key schedule from the session secret and transcript hash:

```
k_ctrl_c2s, k_ctrl_s2c
k_input_c2s
k_media_s2c
```

- Replay protection: per-direction counter plus a 64-packet window.
- Pairing stores the peer identity key and a display name in the Keychain (Apple) or DPAPI (Windows).
- SAS: six digits derived from the transcript. Both sides show it. The human compares it.
- No forward secrecy gap: ephemeral session keys protect past traffic if a long-term key leaks later.

### 4.7 Input injection

**macOS target**
- `CGEvent` posted to `.cghidEventTap`. Requires Accessibility trust.
- Coordinate space: global display space, top-left origin, negative values allowed.
- Unicode text via `CGEventKeyboardSetUnicodeString`.
- Suppression for edge switching via a `CGEventTap` at `.cgAnnotatedSessionEventTap`.

**Windows target**
- `SendInput` with absolute normalized coordinates over the virtual desktop.
- Per-monitor DPI awareness v2.
- Unicode via `KEYEVENTF_UNICODE`.
- Suppression via `WH_KEYBOARD_LL` and `WH_MOUSE_LL`.

**Both**
- Never inject while the target is locked. Detect and report.
- Release all keys and buttons on disconnect. This prevents stuck modifiers.

### 4.8 Control models

**Session mode (iPhone, iPad)**
- Pick a target from the nearby list.
- The top 40% of the screen is a trackpad. The bottom is the keyboard.
- Trackpad gestures: tap to click, two-finger scroll, two-finger tap for right click, drag with a long press, three-finger swipe for Mission Control.
- A hardware keyboard, when attached, sends HID usages through `UIKeyCommand`.
- The app holds an exclusive input lease on the target.

**Edge mode (Mac, PC)**
- A canvas holds one rectangle per machine. Dragging sets the relative arrangement.
- When the cursor reaches a shared edge, the origin captures the pointer, asks the neighbor for a lease, and forwards input.
- Returning across the edge releases the lease.
- Visual feedback: a thin glow on the edge, plus a HUD with the active target name.
- Layouts are stored per controller, not per target.

**Arbitration**
- One input lease per target at a time. TTL 2 s, renewed at 2 Hz.
- A stale lease expires after 1 s of silence.
- Manual "take control" preempts an idle lease. Active typing is never preempted silently.

### 4.9 Pairing ceremony

1. The target shows the particle cloud. The controller opens the scanner.
2. The cloud carries the full `meshlink://pair` link in eight frames at 12 fps. Each frame is a 15 by 15 grid: three 3 by 3 corner markers, a 3-bit frame index in the fourth corner, and a 23-byte Reed-Solomon block (13 data bytes plus 10 parity bytes, correcting five byte errors) in the remaining cells. The link stream is `[length][UTF-8 link][CRC-32]`, so a link is up to 91 bytes.
3. The decoder tries four rotations and mirroring, corrects up to five byte errors per frame, collects frames until CRC-32 matches, and requires the `meshlink://pair` prefix. The iPhone camera crops the center 60 percent of the frame and classifies cells by warm-versus-cool pixel brightness.
4. The controller verifies the fingerprint against the identity key it receives on the control channel.
5. The controller returns its identity key and a signature over the transcript.
6. Both sides show a 6-digit SAS. The user confirms on both.
7. Keys are stored. The session key is derived. The pair is complete.

Fallbacks, always available:
- A QR code with the same link. Scan with `AVCaptureMetadataOutput`. The Mac and Windows pairing sheets offer "Use QR".
- "Copy link" on the Mac sheet, pasted into the controller.
- A 6-digit code typed by the user. Same SAS, no camera.

Visual design:
- One uniform particle sphere with no visible tile or border. The Mac draws 6,800 particles on a 360 point SwiftUI Canvas; Windows draws 6,000 on a 320 point HTML canvas.
- Particles inside a centered ±0.54 square carry the grid by color: warm white for 1, pale blue for 0. Particles outside use a neutral warm and cool mix.
- The sphere roils at 30 fps; the code frames advance at 12 fps.

### 4.10 UI surfaces

| Surface | Content |
|---|---|
| iOS/iPadOS | Nearby devices, pairing scanner, trackpad, keyboard, clipboard, files, screen view |
| macOS/Windows | Menu bar or tray, device list, layout canvas, pairing window with the cloud, permissions onboarding, settings, screen viewer |
| Shared | Status (connected, leased, streaming), error banners |

### 4.11 Repository layout

```
meshlink/
├── PLAN.md
├── README.md
├── docs/
│   ├── protocol.md
│   ├── pairing.md
│   └── adr/
├── crates/
│   ├── meshlink-proto/      # messages, codec, test vectors
│   ├── meshlink-crypto/     # X25519, Ed25519, AEAD, HKDF
│   ├── meshlink-net/        # mDNS, WS, UDP, sessions
│   ├── meshlink-input/      # macOS + Windows injection and hooks
│   ├── meshlink-capture/    # ScreenCaptureKit, WGC, encoders
│   ├── meshlink-clipboard/
│   └── meshlinkd/           # headless target daemon
├── apps/
│   └── desktop/             # Tauri v2, macOS + Windows
├── apple/
│   ├── MeshlinkKit/         # Swift package: proto, crypto, net, discovery
│   ├── MeshlinkApp/         # iOS/iPadOS SwiftUI app
│   └── MeshlinkKitTests/
└── tools/
    ├── loopback/            # synthetic input and latency harness
    └── visual-code/         # encoder, decoder, golden frames
```

Why Tauri for the Mac as well: one input-injection implementation, one protocol stack, one UI codebase. A native SwiftUI shell can wrap the Rust daemon later if the menu bar needs a more native feel. Revisit trigger: macOS polish complaints after M4.

---

## 5. Protocol v1 summary

| Item | Value |
|---|---|
| Protocol version | `meshlink/1` |
| Discovery | `_meshlink._tcp`, TXT `v=1` |
| Control | `ws://<host>:47800`, JSON before auth, sealed binary after |
| Input | UDP `47801`, stream 0 |
| Media | UDP `47801`, stream 1 |
| Max control frame | 1 MiB (bulk uses chunked frames) |
| Input rate | device rate, 250 Hz target render |
| Keepalive | WS ping every 5 s, UDP hello every 10 s |
| Clock | Monotonic milliseconds in the session |

All multi-byte fields are little-endian. The full message table lives in `docs/protocol.md`, written in M0.

---

## 6. Milestones

Estimates assume one developer with AI assistance. They are ranges, not commitments.

### M0 — Skeleton (2 days)
- Monorepo, CI, Rust workspace, Swift package, Tauri shell.
- `docs/protocol.md`, ADRs 0001–0004.
- `meshlink-probe`: advertise, browse, connect, echo.
- **Done when:** the Mac app finds the iPhone app by mDNS, and an echo round-trip succeeds both ways.

### M1 — Pairing (10 days)
- Identity keys, Keychain and DPAPI storage.
- Particle cloud renderer on iOS and web.
- Camera scanner, frame collector, QR fallback, SAS screen.
- Paired device store, reconnect authentication, unpair.
- **Done when:** iPhone pairs with the Mac in under 15 s. A corrupted code fails. Reconnect needs no scan.

### M2 — Mac target and iOS controller (6 days)
- Accessibility onboarding, `CGEvent` injection, HID to `CGKeyCode` map, Unicode text.
- Trackpad area, custom keyboard, modifiers, hardware keyboard, haptics.
- **Done when:** typing, clicking, dragging, and scrolling work in TextEdit. Median input latency is under 10 ms on LAN.

### M3 — Windows target (8 days)
- `SendInput`, DPI awareness, Unicode, key mapping, permission-free install.
- Tray app, target mode, firewall rule prompt.
- **Done when:** the iPad controls the PC with the same feature set as the Mac.

### M4 — Edge switching (8 days)
- macOS `CGEventTap` capture in the Swift app; `WH_MOUSE_LL` and `WH_KEYBOARD_LL` in the Windows daemon.
- Swift pair-client for Mac-to-PC pairing, plus an edge controller session.
- Layout canvas, edge geometry, lease protocol, HUD, stuck-key recovery.
- Keyed input openers so the phone and the edge controller coexist.
- **Done when:** the Mac cursor crosses onto the PC and back. Copy-paste shortcuts arrive at the right machine. No stuck modifiers after a cable pull.

### M5 — Clipboard and files (8 days)
- Text and PNG clipboard, loop prevention, `UIPasteControl` on iOS.
- File transfer over chunked control frames, progress, resume, checksum.
- **Done when:** text and images sync both ways. A 1 GB file arrives intact with a matching SHA-256.

### M6 — Screen view (15 days)
- M6a: MJPEG pipeline at 24 fps, correct input mapping, and a visible cursor.
- M6b: hardware H.264, adaptive bitrate, WebCodecs decode with a native fallback.
- **Done when:** 1080p30 at under 150 ms on LAN, stable for 30 minutes.

### M7 — Multi-monitor and polish (7 days)
- Display enumeration, per-display capture, display switching, layout mapping.
- Onboarding, error states, reduce motion, localization hooks.
- **Done when:** a three-display target maps the cursor correctly on every display.

### M8 — Packaging and transport slot (5 days)
- MSI/NSIS installer, macOS DMG, signing notes, TestFlight when a paid account exists.
- `Transport` trait with `Lan` as the only implementation. ADR for AWDL, BLE, and hotspot.
- **Done when:** a clean machine installs, grants permissions, pairs, and controls in under five minutes.

**Total: about 69 developer days.**

### Status 2026-12-12

- M0-M4 complete. Edge switching works both ways: all four outer edges, Home
  reclaim on both machines, one exclusive pointer lease shared with the phone,
  and cursor hiding on both sides. PC-to-Mac crossing at an internal monitor
  boundary works when the Mac is docked between two PC monitors. Starting
  Mac-to-PC control from both Mac edges in that same dock is the remaining
  edge case.
- M5 complete on the Mac, the Windows GUI, and iOS: text and PNG clipboard
  both ways, files both ways with SHA-256 verification, resume from `.parts`,
  Windows drag-and-drop, and GUI auto-retry. Clipboard sync is automatic on
  copy while edge control is connected; the manual Send and Receive buttons
  are gone.
- M6a complete: MJPEG screen view on iOS, Mac, and Windows, full canvas, and
  adaptive quality at 24 fps. The Windows capture draws the cursor. `video_start` carries a display index, the Windows target
  captures that display, and the Mac viewer has a display picker. H.264 is
  deliberately off. It stays parked until a low-latency pipeline exists.
- M7 mostly complete: real monitor enumeration, both PC displays, synced
  arrangement with revision last-write-wins, stacked auto-arrange, per-display
  screen view, and an infinite canvas with pan and zoom. Pointer samples leave
  the Mac event tap directly and render at 250 Hz on the PC.
- M9 complete: Tauri Windows shell, tray, close-to-tray, NSIS installer,
  brand, single-instance guard, and the installed app in the interactive
  session.
- Launch at login is done on both apps. The Mac uses `SMAppService.mainApp`
  with a sidebar toggle and a menu bar item. Windows writes an HKCU Run entry
  with `--minimized`, starts in the tray, defaults on once, and exposes a
  sidebar toggle.
- A self-signed `meshlink-local` code-signing certificate now signs the Mac
  app. The designated requirement is stable, so Accessibility and Screen
  Recording grants survive rebuilds. `docs/mac-signing.md` documents setup.
- M8 is nearly complete. The Windows NSIS installer and the macOS DMG both
  build. The DMG lands in `apple/mac/dist/meshlink-0.1.0.dmg`.

### Next, in order

1. Verify sleep and wake: reconnection, lease release, and no stuck keys.
2. Clean-machine run: install, grant, pair, and control in under five minutes.
   Steps are in `docs/release-checklist.md`. Deferred by the user for now.
3. Polish: localization hooks and a first-run onboarding pass.
4. Write the alternate-transport ADR. LAN and Tailscale remain the only paths.
5. Optional: Mac-to-PC control from both Mac edges when the Mac is docked
   between the two PC monitors.
6. H.264 stays parked until a low-latency pipeline exists. MJPEG is the
   reliable path.
7. TestFlight needs a paid Apple account. Not scheduled.

---

### M9 — Windows GUI (deviation, added 2026-12-10)

- The Windows client is not CLI-only. A Tauri v2 shell wraps `meshlinkd` with the same product language as the Mac app: target status, pairing, device list, and the edge arrangement canvas.
- Reuse `apps/desktop` as the base and restyle it to match the Mac Observatory world. No Tauri on macOS.
- **Done when:** the PC can run the GUI, pair a phone and a Mac, arrange screens, and start edge control.

## 7. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Custom visual code fails to decode in real light | Pairing blocks | Build QR first. Ship the cloud as the visual and the QR as the code. Add cloud decoding behind a flag. |
| WebCodecs is unavailable or slow in WKWebView | Screen view stalls | Spike in M6a. Fallback: native `CAMetalLayer` overlay driven by Rust. |
| TCC identity changes on every rebuild | Permissions reset constantly | Fixed bundle ID and a stable local signing certificate from M1. |
| Free team expires every 7 days | Weekly reinstall | Keep a build script. Recommend the paid account before M8. |
| Stuck modifier keys after a drop | Dangerous input | Release-all on disconnect, lease expiry, and a panic hotkey on the target. |
| Windows UIPI blocks input to elevated apps | Partial control | Document the limit. Optional elevated helper later. |
| macOS local network prompt denied | No discovery | Manual host entry and QR endpoint. |
| iOS ATS blocks `ws://` to raw IP addresses since iOS 17 | No control channel on device | Set `NSAllowsLocalNetworking` and `NSLocalNetworkUsageDescription`. Verify in M1 on hardware. |
| H.264 encoder differences across GPUs | Video artifacts | Validate on Intel, Apple Silicon, and one NVIDIA and one AMD PC. |

---

## 8. Explicitly out of scope for 1.0

- Controlling iPhone or iPad system-wide.
- Internet relay, NAT traversal, accounts, cloud sync.
- Login window, lock screen, UAC desktop, secure input fields.
- Audio streaming.
- Relative mouse mode for games.
- Linux targets.
- Android controllers.
- Background operation on iOS.
- App Store release.

---

## 9. Assumptions to confirm during M0

1. The Mac and the PC sit on the same subnet as the Wi-Fi devices. Some routers block multicast between wired and wireless clients. Test early.
2. The PC runs Windows 10 1903+ or Windows 11 with WebView2.
3. The iPhone and iPad run iOS/iPadOS 26 and support Metal.
4. The Mac runs macOS 15 or later.
5. The user accepts the 7-day resign cycle until a paid account exists.
6. No machine is controlled while locked or logged out.

---

## 10. Historical M0 checklist (complete)

1. Create the workspace and CI.
2. Write `docs/protocol.md` and ADR 0001 (transport), 0002 (crypto), 0003 (desktop stack), 0004 (pairing).
3. Build `meshlink-probe` and prove mDNS plus WebSocket echo between the Mac and the iPhone.
4. Record the first latency baseline.

The live status is section 6.

---

## 11. Progress log

Historical entries. Superseded `Pending` and `Next` lines are kept for context;
section 6 is the live status.

### M0 — complete, 2026-12-09

- Rust workspace with proto, crypto, net, input, capture, clipboard, daemon, and probe.
- Swift package `MeshlinkKit` with discovery, control channel, and crypto.
- Bonjour discovery works in both directions between Rust and Swift.
- WebSocket echo works Rust to Swift. Round trip is under 7 ms in process, 36 ms including URLSession setup.
- Cross-language crypto parity is pinned by shared test vectors.
- `docs/protocol.md`, `docs/pairing.md`, ADRs 0001–0004, CI, and the Tauri shell.
### M1a — in progress

- Rust target pairing: QR link, signed transcript, SAS, peer store. Verified end to end with the probe.
- iOS app: SwiftUI scanner, paste fallback, Keychain identity, paired device list.
- Pending: Xcode project generation, simulator build, and an on-device camera test.

### M2 — in progress

- macOS injection: pointer move, buttons, scroll, Unicode text, HID keycode map, modifier flags.
- Sealed UDP input with a replay window, wired into the target loop.
- `meshlinkd doctor` reports Accessibility and displays.
- Verified: a probe sweep moved the real cursor from 557,483 to 1114,625.
- iOS remote screen: trackpad gestures (move, tap, two-finger scroll, long-press drag), custom keyboard with sticky modifiers, hardware key mapping, Unicode text sheet, and the UDP sender.
- Desktop app: target lifecycle, pairing QR, SAS confirmation, paired controller list, Accessibility status, activity log. Pairing uses a separate port so the target stays up.
- Clipboard: text and PNG values, explicit push and pull, SHA-256 digests.
- Files: 256 KiB chunks over the sealed control channel, resume offset, checksum verification, saved to `~/Downloads/meshlink`.
- iOS: toolbar menu for clipboard push/pull and the file importer.
- Verified: clipboard round-trip on the Mac, and a file transfer with matching SHA-256.
- Screen view M6a: monitor capture, JPEG encoding, 16-byte media headers, sealed fragments over UDP, replay window, and a probe viewer. Verified at 2048x1280.
- Screen view M6b: hardware H.264 through ffmpeg's `h264_videotoolbox`, raw Annex-B stream, sealed fragments, probe capture. Verified: 978 KB in 6 s, valid 2048x1280 H.264.
- Windows target M3: `SendInput` mouse, buttons, wheel, Unicode text, HID to virtual-key mapping, extended keys, and per-monitor DPI v2. Cross-checked for `x86_64-pc-windows-msvc`; runtime test on the PC pending.
- Device test passed on 2026-12-10: iPhone 15 (iOS 27.3), xtool build, pairing and sealed session over Tailscale, trackpad, keyboard, file transfer, 5 s keepalive, idle-sleep off. Firewall rule requires the ad-hoc-signed daemon.
- Windows runtime verified on 2026-12-10: pairing over LAN, cursor, keyboard, and mouse from the iPhone. ffmpeg is absent on the PC, so capture stays MJPEG there.
- M4 contract written in `docs/edge-switching.md`: daemon pairing, macOS tap, Windows hooks, layout, leases, staged M4a/M4b/M4c.
- Mac client M7a: native SwiftUI app in `apple/mac/` — Observatory visual world, freeform screen docking canvas, layout persistence, Bonjour discovery, local Ed25519 identity, permission status. The Mac app supersedes the Tauri shell on macOS.
- Swift Mac target M7b: Network.framework WebSocket server, hello/challenge auth, sealed control frames, UDP pointer input, CGEvent injection, clipboard text, file transfer, and QR pairing. The app reuses the Rust identity seed and peer store on first run, so the paired phone keeps working.
- Verified on 2026-12-10: the iPhone connects to the Swift target over Tailscale and controls the Mac with cursor, mouse, and keyboard. The Rust daemon is stopped on macOS and remains the Windows target.
- iOS client: alpha app icon, liquid glass control shelf that morphs from a static 3-line button, quick reconnect, connection-loss banner, device-specific hardware icons, a redesigned device page with a session log, top-right disconnect, and a pinned bottom action bar. Accent is pastel violet. Built with xtool on the iOS 27 SDK; deployment target is iOS 26.
- Pairing cloud (2026-12-15): one uniform particle sphere carries eight 15 by 15 frames by warm/cool tint with no visible tile. Each frame holds a 23-byte Reed-Solomon block (13 data plus 10 parity, correcting five byte errors); the link stream is `[length][UTF-8 link][CRC-32]`. The Swift and TypeScript encoders match byte for byte. Mac and Windows pairing sheets show the cloud with `Use QR` fallback; the Mac sheet also has `Copy link`. The iOS scanner crops the center 60 percent of the camera buffer and decodes via the shared `VisualCodeCapture`. Synthetic capture, rotation, error-correction, and real-screenshot decode tests pass. Pending: live iPhone camera scan of the cloud.
- M4a complete on 2026-12-10: the Mac app pairs with the PC over a `meshlink://pair` link, stores the target, and runs a Swift `CGEventTap` edge controller. The PC accepts it and injects through `SendInput`. Verified: all four edge directions, pointer, clicks, keyboard, scroll, Mac cursor hides while remote and returns on release. The Windows target must run in the interactive desktop session; `SendInput` from session 0 does nothing.
- M4b complete on 2026-12-10: Windows low-level mouse and keyboard hooks, warp-to-center capture, Rust edge session, and PC-to-Mac edge control. Verified both directions with pointer, clicks, keyboard, scroll, cursor hiding, and return. The PC target and edge run in the interactive desktop session (session 1); session 0 cannot inject. Pairing uses `meshlinkd pair-client` with this Mac's QR link.
- Next: the Windows GUI (Tauri) over the Rust daemon, with the edge arrangement canvas. Then M4c (lease arbitration so the phone and both edge controllers coexist, sleep and stuck-key recovery, top and bottom hooks on Windows).
- macOS icon: AppIcon.icns, runtime Dock icon from the Brand asset, header Brand mark. Launchpad cache reset.
- Pending: QR pairing test on a fresh device, edge forwarding, in-app viewer, multi-monitor, packaging.

### M1b — in progress

- Sealed control frames after `auth_ok`, counter nonces, replay window.
- Reconnect authentication: signed ephemeral transcript, stored peer key check.
- Target loop: advertise, authenticate, ping/pong, lease grant, event counting.
- Probe session verified at 1–3 ms sealed round trip.
- Swift: `SealedChannel`, `SessionController`, and a Connect button on each paired device. Typechecked; device test pending.

- Deviation: the Swift probe runs on macOS, not on iOS. The iPhone and iPad app needs an Xcode project and signing, so that lands in M1. Add about 3 days to the M1 estimate for the Xcode target, entitlements, and provisioning.

