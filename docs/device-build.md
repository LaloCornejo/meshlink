# Device build

The iOS 26.2 platform component is not installed on this Mac. Code compiles
against the SDK, but Xcode cannot produce or run an app until the platform is
present.

## 1. Install the iOS platform

Xcode → Settings → Components → iOS 26.2 → Get.

Or from a terminal:

```sh
xcodebuild -downloadPlatform iOS
```

The download is several gigabytes.

## 2. Prepare the iPhone

1. Settings → Privacy & Security → Developer Mode → On.
2. Restart the phone and confirm.
3. Connect the phone to the Mac and tap Trust.

## 3. Generate and sign

```sh
cd apple
xcodegen generate
open Meshlink.xcodeproj
```

In Xcode:

1. Select the `Meshlink` target.
2. Signing & Capabilities → Team → your personal team.
3. If Xcode rejects `com.lalocornejo.meshlink`, change the bundle identifier to
   something unique.
4. Select the phone as the run destination and press Run.

A free personal team signs for seven days. Rebuild weekly.

## 4. Pair

Terminal on the Mac:

```sh
cargo run -p meshlinkd -- pair --name "Mac"
```

On the phone:

1. Open meshlink.
2. Tap `+`.
3. Point the camera at the QR code in the terminal.
4. Compare the six digits on the phone and the terminal.
5. Tap "Codes match", then press Enter in the terminal.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| "No iOS platform" | Component missing | Step 1 |
| Camera shows black | Permission denied, or the simulator | Settings → meshlink → Camera |
| Connection times out | Different networks, or the firewall | Same Wi-Fi. Allow TCP 47800 on the Mac |
| "key does not match the target" | Stale QR | Restart `meshlinkd pair` for a fresh code |
| Pairing rejected | Codes differ | Cancel both, start again |
| App expires | Free team, seven days | Rebuild from Xcode |
