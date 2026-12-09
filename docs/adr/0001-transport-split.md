# 0001. Split control and input across WebSocket and UDP

Status: accepted
Date: 2026-12-09

## Context

WebSocket runs on TCP. A dropped packet stalls every later byte until the
retransmission arrives. For a cursor at 120 Hz, one stall is visible as a hitch.
Keyboard and button events are low rate, and they must not be lost or reordered.

## Decision

Use two channels:

- WebSocket on TCP 47800 for handshake, pairing, keyboard, buttons, clipboard,
  files, leases, and state.
- UDP on 47801 for pointer motion and, later, media.

Motion packets are idempotent absolute positions, so a lost sample is harmless.
The next sample corrects it. Keyboard and buttons stay on the reliable channel.

## Consequences

- Motion feels local even when TCP is recovering.
- Two sockets to manage per peer.
- The UDP path needs its own encryption and replay window.
- NAT and firewall handling is simpler than WebRTC, but both ports must be
  reachable on the LAN.

## Alternatives

- **WebSocket only.** Simplest, but visible stalls under loss.
- **WebRTC data channels.** Unordered and unreliable modes come free, but the
  dependency is large on both platforms and the pairing flow still needs work.
- **QUIC.** Good fit, but Swift's QUIC API is low level and interop testing with
  `quinn` adds risk before the first usable build.
