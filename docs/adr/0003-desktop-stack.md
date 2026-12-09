# 0003. One Rust desktop app for macOS and Windows

Status: accepted
Date: 2026-12-09

## Context

macOS and Windows both need the same target behaviour: input injection,
display capture, clipboard, file transfer, discovery, and a pairing UI with the
particle cloud. The Mac also acts as a controller. The Apple mobile app is Swift.

## Decision

Build one desktop application in Rust with Tauri v2 and a web UI. It ships on
macOS and Windows.

- The Rust core owns input injection, capture, hooks, and the protocol.
- The webview owns layout, settings, and the 3D cloud.
- Timing-sensitive input never crosses the webview boundary.
- Apple mobile stays native SwiftUI, Metal, and CryptoKit.

## Consequences

- One implementation of `SendInput` and `CGEvent`, one protocol stack, one UI.
- Two visual implementations of the cloud: WebGL for desktop, Metal for iOS.
  They share the design, not the code.
- Tauri adds a WebView2 dependency on Windows and uses WKWebView on macOS.
- A native SwiftUI menu bar wrapper can sit on top of the Rust daemon later if
  macOS polish demands it.

## Alternatives

- **Native SwiftUI on macOS plus a Rust daemon.** Best macOS feel, but two UIs
  and an IPC layer before the first usable build.
- **egui and wgpu.** Single binary, no webview, weaker typography and a much
  longer road to the pairing animation.
- **Slint.** Native and fast, smaller ecosystem for 3D.
