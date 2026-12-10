# Pairing design

Status: draft. Implementation starts in M1.

## 1. Goal

Pair two devices with one gesture, with no account, no cloud, and no typing.
The ceremony should look like the Apple Watch cloud: a volume of points that
breathes, converges, and resolves into a shape.

The cloud is not decoration. It carries the target's identity fingerprint, so
the camera does the authentication that a PIN would otherwise do.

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

`p` is the short-lived pairing listener. `tp` is the long-lived target port the
controller stores for reconnects.

## 5. Visual code payload

20 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | Target fingerprint |
| 8 | 6 | Pairing nonce |
| 14 | 1 | Version, 1 |
| 15 | 1 | Flags: bit 0 target is a desktop, bit 1 target can inject input |
| 16 | 4 | CRC-32 of bytes 0..16 |

The same 20 bytes go into the QR fallback. One payload, two carriers.

## 6. Cloud rendering

- 30,000 points in a curl-noise flow field.
- Idle: slow drift inside a sphere of radius 1.
- Pairing: points converge into a torus and the code ring becomes visible.
- Success: points collapse into a checkmark, then disperse.
- Failure: points scatter outward and reform.
- 60 fps target on iPhone and iPad, 30 fps floor.
- Reduce Motion replaces the flow with a static cloud and a fade.

The code ring is a 15 by 15 dot grid:

- 3 by 3 registration markers in three corners. The fourth corner carries the
  frame index.
- 160 payload bits, plus 64 parity bits, spread over the remaining cells.
- Each frame lasts 1/12 second. Eight frames form a cycle.
- Dot luminance alternates between 30 percent and 100 percent so the camera can
  threshold the pattern without clipping.
- The ring rotates slowly, no more than 4 degrees per frame, so a rolling
  shutter does not shear the grid.

The renderer draws the ring above the cloud with a small depth offset. It must
stay legible at 40 cm to 80 cm.

## 7. Scan pipeline (iOS)

1. `AVCaptureSession` at 1920 by 1080, 60 fps, `AVCaptureVideoDataOutput`.
2. `VNDetectRectanglesRequest` finds the screen rectangle.
3. Perspective-correct the rectangle with Core Image.
4. Sample the 15 by 15 grid. Threshold per frame using the registration
   markers.
5. Accumulate frames until the CRC matches and the nonce is fresh.
6. Verify the fingerprint against the identity received on the control channel.
7. Stop the camera and continue the handshake.

Budget: decode within 1.5 seconds at 40 cm to 80 cm under 300 lux. If the
decoder sees no valid frame for 8 seconds, show the QR fallback.

## 8. Fallbacks

| Fallback | When | UX |
|---|---|---|
| QR code | Cloud decode fails, or the user taps "Use QR" | Same 20 bytes, `AVCaptureMetadataOutput` |
| Six-digit SAS | Camera unavailable, or macOS has no camera | Both sides show the same digits, user confirms |
| Manual endpoint | Bonjour blocked | Enter host and port, then SAS |

The SAS is derived from the shared secret and the handshake transcript. It
proves both sides reached the same key. It is not a replacement for the visual
fingerprint check, but it is a valid fallback when the camera is unusable.

## 9. State machine

```
idle
  -> advertising          (target enters pairing mode, shows cloud)
  -> scanned              (controller decoded 20 bytes)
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
| Motion blur | CRC never matches | Shorter exposure, ask the user to hold still |
| Screen reflections | Rectangle detect fails | QR fallback |
| OLED flicker | Frame index repeats | Capture at 60 fps, average two frames |
| Wrong device scanned | Fingerprint mismatch | Abort, show the device names |
| Replay of an old code | Nonce already used | Reject, regenerate |
| Camera permission denied | `AVCaptureDevice.authorizationStatus` | SAS path |

## 11. Why not a plain animation plus a PIN

A PIN is short and typed. It invites brute force and shoulder surfing. A
fingerprint carried by the visual code binds the ceremony to the device the
user is actually looking at. The cloud makes that binding pleasant.
