# meshlink/1 protocol

Status: draft, M0 complete for discovery and echo.
Owner: meshlink.

This document is normative for version 1. All multi-byte integers are
little-endian.

## 1. Roles

| Role | Who | Behaviour |
|---|---|---|
| Target | Mac, Windows PC | Listens, injects input, captures displays |
| Controller | iPhone, iPad, Mac, Windows PC | Dials, sends input, scans the pairing cloud |

One process can hold both roles. A Mac can control a PC while accepting a
session from an iPad, but it grants only one input lease per target.

## 2. Ports and service

| Item | Value |
|---|---|
| Bonjour service | `_meshlink._tcp` |
| Control port | TCP 47800 |
| Data port | UDP 47801 |
| Protocol version | 1 |
| Maximum control frame | 1 MiB |

### TXT record

| Key | Meaning |
|---|---|
| `v` | Protocol version, decimal |
| `id` | Stable device id, 16 hex characters |
| `n` | Display name, UTF-8, at most 63 bytes |
| `caps` | Capability bitmask, hex |

Capability bits:

| Bit | Meaning |
|---|---|
| 0 | Keyboard injection |
| 1 | Pointer injection |
| 2 | Clipboard |
| 3 | File transfer |
| 4 | Screen capture |
| 5 | Multiple displays |

## 3. Control channel

WebSocket over TCP 47800. The URL path is `/`.

### 3.1 Before authentication

Text frames carry one JSON object. Each object has a `t` tag that names the
message. Unknown tags are ignored. Unknown fields are ignored.

### 3.2 After authentication

Every frame is a binary sealed blob:

```
counter u64 | ciphertext | tag[16]
```

- Key: HKDF output for the direction.
- Nonce: 4 zero bytes, then the counter as u64 little-endian.
- AAD: the ASCII direction label, `meshlink/control/c2s` or `meshlink/control/s2c`.
- The plaintext is a UTF-8 JSON object with the same tags.

The counter starts at 1. Zero is invalid. A receiver keeps a 64-packet replay
window.

### 3.3 Messages

| Tag | Direction | Purpose |
|---|---|---|
| `hello` | both | Version, device id, name, capabilities, optional identity |
| `hello_ok` | target | Accepted version and target identity |
| `pair_begin` | target | Identity, nonce, and the start of the pairing transcript |
| `pair_proof` | controller | Signature over the transcript |
| `pair_commit` | both | SAS confirmation |
| `auth_challenge` | target | Random 32-byte nonce |
| `auth_response` | controller | Device id, signature, ephemeral X25519 key |
| `auth_ok` | target | Last plaintext frame. Sealed frames follow |
| `lease_request` | controller | Ask for exclusive input |
| `lease_grant` | target | Lease id, owner, TTL in milliseconds |
| `lease_release` | either | Drop the lease |
| `display_list` | target | Displays with id, name, bounds, scale, primary flag |
| `key` | controller | HID usage, modifier mask, down |
| `button` | controller | Button, down, display, normalized x and y |
| `scroll` | controller | Display, dx, dy |
| `text` | controller | UTF-8 string for Unicode injection |
| `clipboard_offer` | both | Kind, size, SHA-256 |
| `clipboard_data` | both | Kind and base64 payload |
| `file_offer` | sender | Transfer id, name, size, SHA-256 |
| `file_accept` | receiver | Transfer id, resume offset |
| `file_chunk` | sender | Transfer id, offset, base64 payload |
| `file_done` | sender | Transfer id and SHA-256 |
| `video_start` | controller | FPS, quality, codec, display index |
| `video_stop` | controller | Stop the stream |
| `ping` / `pong` | both | Millisecond timestamp |
| `error` | both | Code and message |

Keyboard uses HID usage IDs from the Keyboard/Keypad page. Targets map them to
their native key codes. Text uses `text`, not key codes, so layouts and
non-Latin scripts work.

Modifier mask:

| Bit | Modifier |
|---|---|
| 0 | Shift |
| 1 | Control |
| 2 | Alt or Option |
| 3 | Meta, Command, or Windows |
| 4 | Caps Lock |

## 4. Input datagrams

UDP port 47801, stream 0. One datagram per pointer sample.

### 4.1 Plaintext header, 20 bytes

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | Magic `0x4D4C` |
| 2 | 1 | Version |
| 3 | 1 | Kind: 0 move, 1 scroll, 2 axis |
| 4 | 4 | Sequence |
| 8 | 4 | Timestamp in milliseconds, monotonic |
| 12 | 1 | Display index |
| 13 | 1 | Flags |
| 14 | 2 | X, normalized 0..65535 |
| 16 | 2 | Y, normalized 0..65535 |
| 18 | 2 | Auxiliary, signed. Scroll delta or pressure |

Coordinates are normalized inside the display rectangle. The target maps them
to its own pixel space. This keeps a phone and a 6K display consistent.

Scroll uses kind 1. `aux` carries the vertical delta and flags bit 0 carries
the horizontal sign when needed. The control channel `scroll` message remains
available for high-precision or phase-aware scrolling.

### 4.2 Sealing

```
header[20] | tag[16]
```

- Key: `k_input_c2s`.
- Nonce: 8-byte sequence, zero-padded to 12 bytes.
- AAD: the 20-byte header.
- The header stays in plaintext so a receiver can drop stale packets before
  spending CPU on AEAD.

The sealed datagram is always 36 bytes. Buttons and keys use the reliable
control channel, so they are sent once. Duplicates are detected by sequence.

### 4.3 Rate control

- Motion: every captured sample, up to the device rate. The target renders at
  250 Hz and drops stale samples.
- No adaptive throttle is implemented. Loss is handled by the replay window.
- Keyboard and buttons use the control channel, so they are ordered and
  reliable.

## 5. Media datagrams

The header is 16 bytes. Fragment payloads are at most 1,200 bytes. MJPEG uses
kind 0. Each fragment is sealed independently with the media key.

Reserved for M6. Same port, stream 1, separate key `k_media_s2c`.

```
magic u16 | version u8 | kind u8 | stream u8 | flags u8
seq u32 | ts u32 | length u16
payload[length] | tag[16]
```

- Kind 0: MJPEG frame fragment.
- Kind 1: H.264 NAL fragment.
- Flags bit 0: keyframe.
- Flags bit 1: last fragment of a frame.
- Fragment payload at most 1,200 bytes.
- Keyframes are requested over the control channel.

## 6. Handshake

### 6.1 First pairing

1. The target enters pairing mode and shows the particle cloud. The cloud
   carries the full `meshlink://pair` link with host, ports, fingerprint, and
   a 6-byte nonce over eight Reed-Solomon frames.
2. The controller scans the cloud and decodes the link, or scans the QR tile or
   pastes the link.
3. The controller connects to the link's pairing port and sends `hello` with
   its identity.
4. The target replies `hello_ok` and `pair_begin` with the same nonce.
5. The controller checks that the decoded fingerprint and nonce match.
6. The controller sends `pair_proof`: a signature over
   `("meshlink/pair/v1", controller_id, target_id, nonce, controller_key)`.
7. Both compute the SAS from the shared secret and the transcript.
8. Both display the six digits. The user confirms on both devices.
9. Both store the peer identity and mark the pair complete.

### 6.2 Reconnect

1. Controller connects and sends `hello`.
2. Target replies `hello_ok` and `auth_challenge` with a 32-byte nonce.
3. Controller sends `auth_response` with a signature and an ephemeral X25519
   public key.
4. Target verifies the signature and derives the session keys.
5. Target sends `auth_ok`. It is the last plaintext frame.
6. Both sides switch to sealed frames. The controller's first sealed frame is a
   `ping`; the target answers with a sealed `pong`.

### 6.3 Lease

1. Controller sends `lease_request`.
2. Target grants if no lease exists, or if the current lease is idle for more
   than 1 second.
3. Controller renews every 500 ms. A lease expires after 2 seconds without a
   renewal.
4. On release or expiry the target emits release-all: every key up, every
   button up.

## 7. Errors

| Code | Meaning |
|---|---|
| `version` | Unsupported protocol version |
| `auth` | Signature or nonce invalid |
| `pairing` | Pairing refused or expired |
| `lease` | Lease held by another controller |
| `permission` | Target lacks Accessibility or Screen Recording |
| `busy` | Target is locked or in a secure input field |
| `limit` | Frame or rate limit exceeded |
| `internal` | Unexpected failure |

## 8. Versioning

- A major protocol change bumps `v` in the TXT record and the `proto` field.
- Additive message tags and fields do not bump the version.
- Receivers must ignore unknown tags and fields.
- Version 1 rejects a peer with a different major version and reports `version`.
