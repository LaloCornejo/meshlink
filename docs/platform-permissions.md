# Platform permissions

M1 needs these before discovery, pairing, and injection work on real devices.

## iOS and iPadOS

| Key | Value | Why |
|---|---|---|
| `NSLocalNetworkUsageDescription` | "meshlink finds nearby Macs and PCs on your network." | Local network privacy prompt |
| `NSBonjourServices` | `_meshlink._tcp` | Bonjour browse and advertise |
| `NSCameraUsageDescription` | "meshlink uses the camera to scan the pairing cloud." | Pairing scanner |
| `NSAppTransportSecurity` → `NSAllowsLocalNetworking` | `YES` | Since iOS 17, ATS blocks `ws://` to raw IP addresses without this |
| `UIRequiredDeviceCapabilities` | `arm64`, `metal` | Rendering and crypto assumptions |

Entitlements:

- Wi-Fi Aware is **not** used in 1.0. Do not request it.
- No background modes. The controller must stay in the foreground.

## macOS

| Key | Value | Why |
|---|---|---|
| `NSLocalNetworkUsageDescription` | "meshlink finds nearby devices on your network." | Sequoia local network prompt |
| `NSBonjourServices` | `_meshlink._tcp` | Bonjour |
| `NSCameraUsageDescription` | "meshlink uses the camera to scan the pairing cloud." | Pairing scanner, if the Mac has a camera |

System Settings permissions:

| Permission | API | Notes |
|---|---|---|
| Accessibility | `AXIsProcessTrustedWithOptions` | Required for `CGEvent` posting and the event tap |
| Screen Recording | `CGPreflightScreenCaptureAccess` | Required in M6. No Info.plist key |
| Input Monitoring | `IOHIDCheckAccess` | Required for the raw HID path if we use it in M4 |

TCC binds to the code signature. The app now uses the stable
`meshlink-local` identity from `docs/mac-signing.md`, so grants survive
rebuilds. Re-grant once after changing the signing identity.

## Windows

- No manifest permission for input injection in a normal user session.
- The app cannot inject into elevated windows because of UIPI. Document it.
- Add a firewall rule for TCP 47800 and UDP 47801 on first run.
- WebView2 runtime is required only for the legacy Tauri shell. The GPUI Windows client needs no webview.
