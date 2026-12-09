# 0004. Particle cloud as the pairing carrier

Status: accepted
Date: 2026-12-09

## Context

The product wants the Apple Watch pairing feel: a volume of points that forms a
connection. A decorative animation alone would leave trust to a typed code.
A QR code alone would be functional but forgettable.

## Decision

The particle cloud carries the pairing payload. A 15 by 15 dot ring renders
inside the cloud at 12 fps and encodes 20 bytes: fingerprint, nonce, version,
flags, CRC. The iPhone camera decodes it. The same bytes are available as a QR
code and as a six-digit SAS.

The cloud is always the primary path. QR and SAS are always one tap away.

## Consequences

- Pairing is one gesture, with no typing.
- The decoder is the riskiest component in the product. It gets its own
  milestone exit criteria and a permanent fallback.
- Rendering is duplicated: Metal on iOS, WebGL on desktop.
- The visual code must survive motion blur, reflections, and OLED flicker.
  The design constraints are in `docs/pairing.md`.

## Alternatives

- **Animation plus six-digit code.** Simple and secure enough. Chosen as the
  fallback, not the primary.
- **QR only.** Reliable, but it loses the requested ceremony.
- **BLE proximity.** iOS cannot read distance to an arbitrary peer without
  additional hardware, and it does not bind the key visually.
