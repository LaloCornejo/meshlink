# 0002. Identity, session keys, and sealing

Status: accepted
Date: 2026-12-09

## Context

The app moves keystrokes and screen content between devices on a local network.
It must authenticate peers without a server, survive a hostile LAN, and stay
implementable in both Rust and Swift without exotic dependencies.

## Decision

- Long-term identity: Ed25519 signing key plus X25519 static key, generated from
  one 32-byte seed with domain separation.
- Pairing binds the identity fingerprint through the visual code.
- Each session uses a fresh ephemeral X25519 exchange, signed by the identity
  key, so past traffic stays secret if a long-term key leaks.
- KDF: HKDF-SHA256 over the shared secret, salted with the transcript hash.
  Separate keys per direction and per stream.
- AEAD: ChaCha20-Poly1305, counter nonce, 64-packet replay window.
- SAS: six digits derived from the transcript, shown on both devices.

CryptoKit provides every primitive on Apple platforms. The Rust side uses
`ed25519-dalek`, `x25519-dalek`, `chacha20poly1305`, `hkdf`, and `sha2`.

## Consequences

- No TLS certificates, no ATS exceptions, no certificate pinning.
- Cross-language parity is enforced by shared test vectors.
- Hand-rolled framing means the replay window and nonce rules must be tested.
  They are covered in both implementations.
- The protocol is not Noise, so it has not been formally reviewed. Keep the
  construction close to Noise IK and get a review before a public release.

## Alternatives

- **Noise XX with `snow`.** Strong choice, but Swift needs a C library and the
  pairing flow already establishes identity. Revisit for a 2.0 audit.
- **TLS with self-signed certificates.** Certificate lifecycle on a LAN is
  worse than application-layer AEAD, and iOS ATS needs exceptions.
- **Plain WebSocket on a trusted LAN.** Fails the threat model.
