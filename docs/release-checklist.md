# Release checklist

Run this on a machine that never had meshlink. Target: install, grant, pair,
and control in under five minutes.

## macOS

1. Open `apple/mac/dist/meshlink-0.1.0.dmg`.
2. Drag `meshlink.app` to `Applications`.
3. Open it. Gatekeeper warns because the local identity is not notarized.
   Use Control-click, then Open.
4. Grant Accessibility and Screen Recording in System Settings.
5. Confirm `meshlink` appears in General > Login Items and is enabled.
6. Pair the PC or the phone from the sidebar.
7. Cross the docked edge and return with Control-Option-H.
8. Quit, relaunch, and confirm the grants and the login item survive.

## Windows

1. Run `meshlink_0.1.0_x64-setup.exe`.
2. Launch from the Start Menu shortcut.
3. Confirm the tray icon, close-to-tray, and the target on port 47800.
4. Confirm `Launch at login` is on in the sidebar.
5. Sign out and back in. The app starts in the tray with no window.
6. Pair the Mac or the phone.
7. Test edge control, screen view, clipboard, and a file transfer.
8. Quit from the tray and confirm both processes exit.

## Signing notes

The Mac app uses the local `meshlink-local` certificate. It is signed but not
notarized, so another Mac shows the Gatekeeper prompt. See
`docs/mac-signing.md`. The Windows installer is unsigned, so SmartScreen may
warn. A distribution build needs a Developer ID and a Windows code-signing
certificate.
