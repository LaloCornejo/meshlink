# Edge switching

Status 2026-12-12: M4a, M4b, and M4c are implemented and verified. One pointer
lease arbitrates both edges and the phone. Secure event input releases the
inbound lease and denies new requests. Remaining: verify sleep and wake, and
initiate Mac-to-PC control from both Mac edges when the Mac is docked between
monitors.

Goal: share one physical keyboard and mouse between the Mac and the PC, with
cursor movement across the screen edge. Both directions. Phone controllers keep
working.

## 1. Topology

On macOS the edge controller is the native Swift app in `apple/mac/`. The Rust
daemon serves Windows only. The wire contract is shared, so the two
implementations interoperate.

Each desktop runs one process with two roles:

- **Target**: advertises, accepts controllers, injects input. Already built.
- **Edge controller**: dials the neighbor, authenticates, captures local input,
  and forwards it while the pointer is on the other machine.

```
   Mac daemon  ── sealed control + UDP input ──►  PC daemon
   target +                                             target +
   edge controller                                      edge controller
        ▲                                                    ▲
        └──────────── iPhone controller (optional) ───────────┘
```

## 2. Missing daemon pieces

### 2.1 Pair two daemons

`meshlinkd pair` already stores a controller. The Mac needs the opposite:
dial a pairing link and store the target.

```
meshlinkd pair-client --link "meshlink://pair?..." --name "Mac"
```

This reuses the probe's pairing logic, but with the daemon identity and the
daemon peer store. It also stores a `target.json` with the URL, device id, and
public keys.

### 2.2 Edge controller session

```
meshlinkd edge --neighbor 192.168.100.19:47800 --edge right
```

macOS builds the same flow into the SwiftUI app: the arrangement canvas owns
the layout, and the app runs the capture tap. `meshlinkd edge` is the Windows
entry point.

Flow: load identity and target, connect WebSocket, authenticate with the
challenge/response, derive session keys, then start capture. The capture stays
armed locally. It requests the pointer lease only when the pointer crosses the
edge.

The Windows shell writes `stop` and a newline to the edge process stdin to end a
session. The loop releases held keys and buttons before it exits.

### 2.3 Pointer ownership lease

The target is the authority for its pointer. A controller requests a lease when
its pointer crosses the edge. The target grants one owner at a time and gates
pointer, button, scroll, and key injection on that owner. The lease carries a
two-second TTL and the controller renews it while it owns the pointer.

Windows supports all four edges: left, right, top, and bottom. The GUI computes
the side from the Mac plate position and starts the edge process with that side.

- A second controller is denied while a lease is live.
- The target Home chord revokes the lease and returns its cursor to the center.
- A revoked lease cannot be renewed with the same lease id for two seconds, so
  the controller stops forwarding and shows its cursor.
- On Windows, the target and the edge process share `pointer-session` in the app
  data directory. The marker is created atomically, so the local edge cannot
  start while the target is inbound, and the target denies inbound while the
  local edge is outbound.
- The Mac app enforces the same rule in-process: an inbound lease pauses the
  outgoing edge, and an outgoing lease blocks new inbound leases.

Home chords:

| Device | Chord |
|---|---|
| Mac local | Control + Option + H |
| Windows local | Control + Alt + Space |

The phone controller also requests a lease for the lifetime of its session.

### 2.4 Layout sync

The Mac and the Windows GUI share the arrangement over the sealed control
channel. The payload is a revision, the Mac screen size, and plate positions in
canvas points. Each side writes the layout when its revision is newer, and the
Mac polls every two seconds. A drag on either canvas reaches the other canvas
within the poll interval.

### 2.5 Installed Windows client

The Windows client ships as an NSIS installer. The binary runs without a
console, owns the target and edge child processes, and enforces a single
instance so launching the shortcut while it lives in the tray opens the existing
window instead of starting a second target.

## 3. Layout

A JSON file at `~/Library/Application Support/meshlink/meshlink/layout.json`
(macOS) or `%APPDATA%\meshlink\meshlink\layout.json` (Windows):

```json
{
  "local": "mac",
  "screens": [
    { "id": "mac", "name": "Mac", "x": 0,    "y": 0, "width": 2048, "height": 1280 },
    { "id": "pc",  "name": "PC",  "x": 2048, "y": 0, "width": 1024, "height": 768 }
  ],
  "neighbors": {
    "mac": { "right": { "screen": "pc", "host": "192.168.100.19", "port": 47800 } },
    "pc":  { "left":  { "screen": "mac", "host": "192.168.100.21", "port": 47800 } }
  }
}
```

All four edges (left, right, top, and bottom) are supported. The Windows UI resolves the bottom edge automatically when the Mac sits below a display; `meshlinkd edge --edge` accepts only `left`, `right`, `top`, or `bottom`, and rejects other values at startup.

## 4. Edge state machine

```
local
  pointer reaches the shared edge
    -> request lease
    -> remote (virtual cursor enters at the neighbor's opposite edge)

remote
  suppress local events
  forward motion / buttons / keys / scroll
  track the virtual cursor
  virtual cursor reaches the neighbor's far edge
    -> release lease
    -> local (warp the local pointer to the shared edge)
```

- Virtual cursor starts at `x = 0` on the neighbor when moving right.
- Vertical position maps by ratio, clamped.
- Motion is sent as absolute normalized coordinates over UDP.
- Buttons, keys, and scroll use the sealed control channel.
- Release always sends key-up and button-up for everything, then releases the
  lease.
- Emergency release: `Ctrl+Option+Esc` on macOS, `Ctrl+Alt+Esc` on Windows.
  The target also releases on lease expiry.

## 5. Capture

### macOS

- Active `CGEventTap` at `AnnotatedSession` with mouse move, drag, buttons,
  scroll, key down/up, and flags changed.
- Dedicated thread with a `CFRunLoop`.
- Return the event unchanged in `local`, drop it in `remote`.
- Needs Accessibility, already granted.
- Secure input fields cannot be captured; release the lease when flags change
  indicates secure input.

### Windows

- `WH_MOUSE_LL` and `WH_KEYBOARD_LL` on a dedicated thread with a message loop.
- Return `1` from the hook to suppress, `CallNextHookEx` to pass through.
- Mouse hook gives screen coordinates; compute deltas in the hook.
- Keyboard hook gives `vkCode`; map to HID usage.
- Needs no permission prompt. Elevated windows remain out of scope.

## 6. Handler contract

The capture callback must never block. It pushes a small enum into an
`mpsc` channel:

```rust
enum Captured {
    Move { dx: i32, dy: i32 },
    Button { button: u8, down: bool },
    Scroll { dx: i32, dy: i32 },
    Key { usage: u16, down: bool },
    ReleaseAll,
}
```

A Tokio task owns the session and drains the channel. The capture state machine
runs in the callback and reads a shared `Arc<Mutex<EdgeState>>`.

## 7. Leases and arbitration

- Reuse `lease_request` / `lease_grant` / `lease_release`.
- One active edge lease per target. The phone takes priority when it is
  actively typing; otherwise the edge controller wins after 1 s idle.
- TTL 2 s, renew every 500 ms.
- On release, send release-all and clear the virtual cursor.
- On disconnect, the target releases all keys and buttons. Already implemented
  in the target loop.

## 8. Milestones

### M4a — Mac to PC, right edge (2–3 days)

- `pair-client` and `target.json`.
- Daemon edge session client.
- macOS capture tap and channel.
- Right-edge transition Mac → PC, far-edge return.
- Test: move the Mac pointer into the PC, type, return.

### M4b — PC to Mac, left edge (2–3 days)

- Windows mouse and keyboard hooks.
- Left-edge transition PC → Mac.
- Test both directions with the phone connected.

### M4c — Layout and polish (1–2 days)

- Tauri layout canvas reads and writes `layout.json`.
- Edge HUD, stuck-key recovery, sleep/wake handling.
- Multi-controller arbitration tests.

## 9. Test matrix

| Test | Expected |
|---|---|
| Mac cursor to right edge | Enters PC at left edge |
| Move back to PC left edge | Returns to Mac right edge |
| Type across the boundary | Keys land on the active machine only |
| Cmd/Ctrl shortcuts | Stay on the active machine |
| Phone connects while edge active | Lease arbitrates, no stuck keys |
| Home on the target while remote | Target cursor returns local; controller shows its cursor |
| Edge on a target with an inbound lease | Outbound request is denied; pointer stays local |
| Top edge from the PC with the Mac above | Enters the Mac at its bottom edge |
| Bottom edge from the PC with the Mac below | Enters the Mac at its top edge |
| Drag a plate on either canvas | The other canvas shows the same position |
| Send text or PNG clipboard | The other machine pasteboard receives it |
| Send a file from the PC | It lands in Downloads/meshlink with a matching SHA-256 |
| Edge controller killed | Target releases all input |
| Secure input field on Mac | Lease releases, no capture |
| Sleep and wake | Controllers reconnect |

## 10. Risks

- TCC and secure input block capture; must fail safe.
- Windows hooks must not deadlock the UI thread.
- A crash while remote can leave stuck keys; release on lease expiry and on
  process exit.
- Two controllers can fight for the pointer; the lease must be explicit.
- Tailscale address changes after a network switch; reload the layout and
  reconnect.
