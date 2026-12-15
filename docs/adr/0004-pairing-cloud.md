# 0004. Particle cloud as the pairing carrier

Status: accepted; implementation revised 2026-12-15
Date: 2026-12-09

## Context

The product wants the Apple Watch pairing feel: a volume of points that forms a
connection. A decorative animation alone would leave trust to a typed code.
A QR code alone would be functional but forgettable.

## Decision

The particle cloud carries the full `meshlink://pair` link. The renderer shows
one uniform 3D particle sphere with no QR tile or border. Particles inside a
centered square carry eight 15 by 15 frames by color: warm white is 1 and pale
blue is 0. Particles outside the square use a neutral warm and cool mix, so
the sphere looks luminous and has no visible code boundary.

Each frame is a 15 by 15 grid. Three corners hold solid 3 by 3 registration
markers. The top row of the fourth corner carries the 3-bit frame index, and
its other six cells stay dark. The remaining 189 cells carry a 23-byte
Reed-Solomon block (13 data bytes plus 10 parity bytes, correcting five byte
errors) and five zero bits. Each data block is one frame index byte plus 12
stream bytes. The stream is `[length][UTF-8 link][CRC-32]`, padded with zeros.
Eight frames carry up to 96 stream bytes, or a 91-byte link.

The Mac and Windows targets show the cloud at 12 code frames per second. The
iPhone and iPad camera samples a centered square crop and classifies cells by
warm-versus-cool brightness. The decoder accepts all four rotations and
mirroring, accumulates valid frames, checks CRC-32, and returns the link.

The cloud is the primary path. QR (`Use QR`), `Copy link`, and the six-digit
SAS stay one tap away.

## Consequences

- Pairing is one gesture, with no typing, and carries the host, ports, and
  token in one carrier.
- The decoder is the riskiest component in the product. It gets a permanent QR
  fallback and a synthetic capture test.
- Rendering is duplicated in SwiftUI Canvas (360 points, 6,800 particles) and
  HTML canvas 2D (320 points, 6,000 particles). Cell classification and frame
  encoding are duplicated in Swift and TypeScript and pinned by a cross-check.
- Color contrast is subtle by design, so capture must compare red-to-blue
  balance instead of thresholding brightness alone.
- The visual code must survive motion blur, reflections, and OLED flicker.
  The design constraints are in `docs/pairing.md`.

## Alternatives

- **Animation plus six-digit code.** Simple and secure enough. Chosen as the
  fallback, not the primary.
- **QR only.** Reliable, but it loses the requested ceremony.
- **BLE proximity.** iOS cannot read distance to an arbitrary peer without
  additional hardware, and it does not bind the key visually.
