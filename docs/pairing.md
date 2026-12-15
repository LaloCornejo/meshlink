# Pairing design

Status: implemented. The Mac and Windows targets render the cloud. The
iPhone and iPad camera scans it.

## 1. Goal

Pair two devices with one gesture, with no account, no cloud, and no typing.
The ceremony should look like the Apple Watch cloud: one luminous sphere of
points with no visible code tile.

The cloud is not decoration. It carries the full `meshlink://pair` link, so
the camera reads the host, ports, and pairing token in one gesture.

## 2. Threat model

| Threat | Mitigation |
|---|---|
| Attacker on the LAN tries to pair silently | Pairing requires a physical scan or a typed SAS |
| Attacker relays the visual code | Nonce is single-use and expires after 90 seconds |
| Attacker replays a captured session | Ephemeral X25519 per session, counter nonces |
| Attacker reads traffic | ChaCha20-Poly1305 on every control and input packet |
| Lost device | Unpair from either side revokes the stored identity |

Out of scope for 1.0: a compromised target device, a camera pointed at the
screen from another room, and malware with Accessibility rights.

## 3. Identity

Each device has an Ed25519 signing key and an X25519 agreement key. The seed is
32 random bytes. Store it in the Keychain on Apple platforms and DPAPI on
Windows.

The fingerprint is:

```
SHA-256("meshlink/fingerprint/v1" || ed25519_public)[0..8]
```

## 4. Pairing link

```
meshlink://pair?v=1&h=HOST&p=PAIRING_PORT&tp=TARGET_PORT&d=BASE64URL
```

`p` is the short-lived pairing listener. `tp` is the long-lived target port
the controller stores for reconnects. `d` carries the version, fingerprint,
nonce, and flags.

The Mac pairing sheet shows "Copy link" so a controller can paste the link
without a camera. The iOS scanner also accepts a pasted link.

## 5. Visual frames

Eight frames form one cycle. Each frame is a 15 by 15 grid of 225 cells.

- Three corners hold solid 3 by 3 registration markers in warm white.
- The top row of the fourth corner carries the 3-bit frame index. Its other
  six cells stay dark.
- The remaining 189 cells carry a 23-byte Reed-Solomon block and five zero
  bits.
- The Reed-Solomon block is 13 data bytes plus 10 parity bytes over GF(256)
  with primitive polynomial `0x11D` and roots `α^0` through `α^9`. It corrects
  up to five byte errors.
- The 13 data bytes are one frame index byte plus 12 link-stream bytes.
- The link stream is `[length][UTF-8 link][CRC-32]`, padded with zeros.
- Eight frames carry up to 96 stream bytes, or a 91-byte link.

Code bits are data bit 0 first, row-major, skipping the corner cells. The
decoder tries all four rotations and horizontal mirroring.

The Swift encoder in `apple/Sources/MeshlinkKit/VisualCode.swift` and the
TypeScript encoder in `apps/windows/src/lib/visualCode.ts` must produce the
same bytes. A cross-check test pins them together.

## 6. Cloud rendering

- The Mac draws 6,800 particles on a 360 by 360 point SwiftUI Canvas. Windows
  draws 6,000 particles on a 320 by 320 canvas.
- Particle positions fill a sphere of radius 0.94, projected to the canvas
  center. Each particle rotates at its own speed for a roiling flow.
- The cloud uses one particle population. There is no separate ring, tile, or
  border.
- A particle inside the centered square `±0.54` of half canvas takes the color
  of its grid cell: warm white `(255, 249, 240)` for 1, pale blue
  `(184, 209, 255)` for 0.
- A particle outside the square takes warm white when its fixed tint is below
  0.47, otherwise pale blue. The mix keeps the sphere uniform.
- Particle radius scales with depth from 0.35 to 0.80 of half canvas units
  times `0.75 + 0.50 * depth`. Alpha is `0.58 + 0.36 * depth`.
- Code frames advance at 12 fps. The ambience runs at 30 fps. A soft teal and
  violet core glow sits behind the sphere.
- The confirming phase speeds the animation up by 25 percent.

## 7. Scan pipeline (iOS)

1. `AVCaptureSession` runs at 1920 by 1080 with a `AVCaptureVideoDataOutput` at
   16 fps. `AVCaptureMetadataOutput` handles QR in parallel.
2. The scanner crops the center 60 percent square of the camera buffer and
   renders it to a 360 by 360 RGBA image.
3. `VisualCodeCapture` finds the bright particle bounds and the brightness
   centroid of the sphere.
4. It tries a list of square sizes around the cloud bounds and small center
   offsets.
5. For each 15 by 15 cell it sums signed weights of bright pixels. Warm pixels
   add `luma - 45`; cool pixels subtract it. A threshold splits the cells into
   bits.
6. `VisualCodeDecoder` checks each orientation with Reed-Solomon correction
   and collects frame payloads.
7. Once frame 0 fixes the link length and all needed frames are present, the
   decoder verifies CRC-32 and the `meshlink://pair` prefix.
8. The scanner stops the camera and continues the pairing handshake.

## 8. Fallbacks

| Fallback | When | UX |
|---|---|---|
| QR code | Cloud decode fails, or the user taps "Use QR" | Full link in a QR tile, `AVCaptureMetadataOutput` |
| Copy link | Camera unavailable, or the user prefers paste | "Copy link" on the Mac sheet; paste on the controller |
| Six-digit SAS | Camera unavailable, or macOS has no camera | Both sides show the same digits, user confirms |
| Manual endpoint | Bonjour blocked | Enter host and port, then SAS |

The SAS is derived from the shared secret and the handshake transcript. It
proves both sides reached the same key.

## 9. State machine

```
idle
  -> advertising          (target enters pairing mode, shows cloud)
  -> scanned              (controller decoded the pairing link)
  -> connected            (WebSocket hello)
  -> proof_sent           (controller signature)
  -> sas_pending          (both show six digits)
  -> paired               (user confirmed, keys stored)
  -> failed               (timeout, bad CRC, bad signature, user cancel)
```

Timeouts:

| State | Limit |
|---|---|
| advertising | 90 seconds, then hide the cloud |
| scanned to connected | 20 seconds |
| sas_pending | 60 seconds |
| failed | returns to idle after 3 seconds |

## 10. What can go wrong

| Failure | Detection | Recovery |
|---|---|---|
| Motion blur | Reed-Solomon or CRC fails | Hold still, move closer |
| Reflections or glare | Bright bounds drift or cells wash out | Adjust angle, use QR |
| OLED flicker | Frame index repeats | Capture at 16 fps across multiple cycles |
| Camera off-center | Centroid or bounds wrong | Center the cloud in the camera preview |
| Wrong device scanned | Link or handshake mismatch | Abort, show the device names |
| Replay of an old code | Nonce already used | Reject, regenerate |
| Camera permission denied | `AVCaptureDevice.authorizationStatus` | Paste the link or use the SAS path |

## 11. Why not a plain animation plus a PIN

A PIN is short and typed. It invites brute force and shoulder surfing. A
link carried by the visual code binds the ceremony to the device the user is
actually looking at. The cloud makes that binding pleasant.
