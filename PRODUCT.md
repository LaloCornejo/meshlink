# meshlink

## What it is

meshlink shares one keyboard, mouse, and clipboard across a Mac, a Windows PC,
an iPhone, and an iPad over LAN or Tailscale. Devices pair with a scanned code
and a six-digit SAS. No cloud account.

## Surfaces

- **macOS app** — Swift/SwiftUI. This surface. Acts as a target, shows the
  discovered devices, and arranges which screen edge leads to which neighbor.
- **iOS/iPadOS app** — Swift/SwiftUI, built with xtool. Controller only.
- **Windows client** — Tauri GUI plus the Rust `meshlinkd` sidecar. Target and
  edge controller.

The Mac app does not embed the Rust daemon. Rust ships on Windows only.

## Users

One person with two desktops and two Apple mobile devices on the same desk.
They switch machines many times an hour. They notice latency, stuck modifiers,
and anything that makes the desk feel unlike one computer.

## Jobs

1. Pair a nearby device without reading an IP address.
2. See what is connected, and what needs a permission.
3. Place screens on a canvas so edges match the physical desk.
4. Cross an edge and keep typing on the other machine.
5. Recover from a stuck key, a sleep, or a dropped link without a reboot.

## Truth

- Discovery, the pairing code, and the sealed session exist and are verified.
- Edge forwarding works in both directions, with one pointer lease, Home
  reclaim, clipboard, files, screen view, layout sync, and launch at login.
- The Mac canvas is the live arrangement surface; the forwarding engine uses
  the same geometry.
- Remaining: clean-machine validation, secure-input lease release, sleep and
  wake verification, localization and first-run polish, and the alternate
  transport ADR.

## Non-goals

- Remote desktop over the internet.
- Accounts, sync services, telemetry.
- Decorative dashboards, fake metrics, or demo data presented as real.
