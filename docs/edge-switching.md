# Edge switching

Status: implementation contract for M4.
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
challenge/response, derive session keys, request a lease, then start capture.

The Windows shell writes `stop` and a newline to the edge process stdin to end a
session. The loop releases held keys and buttons before it exits.

### 2.3 Multiple controllers on one target

The target currently keeps one `InputOpener`. Change it to a map keyed by
device id and try each opener for each UDP datagram. The first that authenticates
wins and records the datagram source address for media. This lets the phone and
the edge controller coexist.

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

For M4 only left and right edges matter. Top and bottom are reserved.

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
