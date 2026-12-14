import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

/// Posts input into the current user session.
///
/// The process needs Accessibility trust. Secure input fields reject synthetic
/// events at the platform level; this code cannot see or type into them.
final class InputInjector: @unchecked Sendable {
    private let source: CGEventSource?
    private let lock = NSLock()
    private var flags: CGEventFlags = []
    private var lastPoint = CGPoint(x: 0, y: 0)
    private var pressedKeys: Set<UInt16> = []
    private var pressedButtons: Set<UInt8> = []

    init() {
        source = CGEventSource(stateID: .hidSystemState)
    }

    func move(display: UInt8, x: UInt16, y: UInt16) {
        let point = point(display: UInt32(display), x: x, y: y)
        lock.lock()
        lastPoint = point
        let (type, button): (CGEventType, CGMouseButton)
        if pressedButtons.contains(0) {
            (type, button) = (.leftMouseDragged, .left)
        } else if pressedButtons.contains(1) {
            (type, button) = (.rightMouseDragged, .right)
        } else if pressedButtons.contains(2) {
            (type, button) = (.otherMouseDragged, .center)
        } else {
            (type, button) = (.mouseMoved, .left)
        }
        lock.unlock()
        postMouse(type: type, point: point, button: button)
    }

    func button(button: UInt8, down: Bool, display: UInt32, x: UInt16, y: UInt16) {
        let point = point(display: display, x: x, y: y)
        let (downType, upType, mouseButton): (CGEventType, CGEventType, CGMouseButton) = switch button {
        case 1: (.rightMouseDown, .rightMouseUp, .right)
        case 2: (.otherMouseDown, .otherMouseUp, .center)
        default: (.leftMouseDown, .leftMouseUp, .left)
        }
        lock.lock()
        lastPoint = point
        if down {
            pressedButtons.insert(button)
        } else {
            pressedButtons.remove(button)
        }
        lock.unlock()
        postMouse(type: down ? downType : upType, point: point, button: mouseButton)
    }

    func scroll(dx: Int32, dy: Int32) {
        lock.lock()
        let point = lastPoint
        lock.unlock()
        guard let event = CGEvent(
            scrollWheelEvent2Source: source,
            units: .pixel,
            wheelCount: 2,
            wheel1: dy,
            wheel2: dx,
            wheel3: 0
        ) else { return }
        event.location = point
        mark(event)
        event.post(tap: .cghidEventTap)
    }

    func key(usage: UInt16, modifiers: UInt8, down: Bool) {
        updateModifiers(usage: usage, down: down, reported: modifiers)
        if usage != 0x39 {
            lock.lock()
            if down {
                pressedKeys.insert(usage)
            } else {
                pressedKeys.remove(usage)
            }
            lock.unlock()
        }

        guard let code = Self.keycodes[usage] else { return }
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
            return
        }
        lock.lock()
        event.flags = flags
        lock.unlock()
        mark(event)
        event.post(tap: .cghidEventTap)
    }

    func text(_ text: String) {
        guard !text.isEmpty else { return }
        let utf16 = Array(text.utf16)
        guard let down = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: true) else {
            return
        }
        utf16.withUnsafeBufferPointer { buffer in
            down.keyboardSetUnicodeString(
                stringLength: buffer.count,
                unicodeString: buffer.baseAddress
            )
        }
        mark(down)
        down.post(tap: .cghidEventTap)

        if let up = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: false) {
            mark(up)
            up.post(tap: .cghidEventTap)
        }
    }

    /// Release every key and button this injector pressed.
    func releaseAll() {
        lock.lock()
        let keys = pressedKeys
        let buttons = pressedButtons
        let point = lastPoint
        pressedKeys.removeAll()
        pressedButtons.removeAll()
        flags = []
        lock.unlock()

        for usage in keys {
            guard let code = Self.keycodes[usage],
                  let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: false)
            else { continue }
            mark(event)
            event.post(tap: .cghidEventTap)
        }
        for button in buttons {
            let type: CGEventType = switch button {
            case 1: .rightMouseUp
            case 2: .otherMouseUp
            default: .leftMouseUp
            }
            let mouse: CGMouseButton = switch button {
            case 1: .right
            case 2: .center
            default: .left
            }
            postMouse(type: type, point: point, button: mouse)
        }
    }

    private func postMouse(type: CGEventType, point: CGPoint, button: CGMouseButton) {
        guard let event = CGEvent(
            mouseEventSource: source,
            mouseType: type,
            mouseCursorPosition: point,
            mouseButton: button
        ) else { return }
        mark(event)
        event.post(tap: .cghidEventTap)
    }

    private func updateModifiers(usage: UInt16, down: Bool, reported: UInt8) {
        lock.lock()
        defer { lock.unlock() }

        switch usage {
        case 0xE0, 0xE4:
            set(&flags, .maskControl, down)
        case 0xE1, 0xE5:
            set(&flags, .maskShift, down)
        case 0xE2, 0xE6:
            set(&flags, .maskAlternate, down)
        case 0xE3, 0xE7:
            set(&flags, .maskCommand, down)
        case 0x39 where down:
            if flags.contains(.maskAlphaShift) {
                flags.remove(.maskAlphaShift)
            } else {
                flags.insert(.maskAlphaShift)
            }
        default:
            break
        }

        // Controllers that do not report a modifier mask send zero. In that
        // case the individual modifier key events above are the source of
        // truth; applying zero would clear Shift or Command on the next key.
        guard reported != 0 else { return }
        if reported & 1 != 0 { flags.insert(.maskShift) } else { flags.remove(.maskShift) }
        if reported & 2 != 0 { flags.insert(.maskControl) } else { flags.remove(.maskControl) }
        if reported & 4 != 0 { flags.insert(.maskAlternate) } else { flags.remove(.maskAlternate) }
        if reported & 8 != 0 { flags.insert(.maskCommand) } else { flags.remove(.maskCommand) }
    }

    private func set(_ flags: inout CGEventFlags, _ flag: CGEventFlags, _ down: Bool) {
        if down {
            flags.insert(flag)
        } else {
            flags.remove(flag)
        }
    }

    private func point(display: UInt32, x: UInt16, y: UInt16) -> CGPoint {
        let bounds = Self.displayBounds(display)
        return CGPoint(
            x: bounds.origin.x + CGFloat(x) / 65_535.0 * bounds.width,
            y: bounds.origin.y + CGFloat(y) / 65_535.0 * bounds.height
        )
    }

    private static func displayBounds(_ index: UInt32) -> CGRect {
        var count: UInt32 = 0
        CGGetActiveDisplayList(0, nil, &count)
        guard count > 0 else { return CGDisplayBounds(CGMainDisplayID()) }
        var displays = [CGDirectDisplayID](repeating: 0, count: Int(count))
        CGGetActiveDisplayList(count, &displays, &count)
        let id = displays.indices.contains(Int(index)) ? displays[Int(index)] : CGMainDisplayID()
        return CGDisplayBounds(id)
    }

    static let injectedMagic: Int64 = 0x4D53_484C

    private func mark(_ event: CGEvent) {
        event.setIntegerValueField(.eventSourceUserData, value: Self.injectedMagic)
    }

    static let keycodes: [UInt16: CGKeyCode] = [
        0x04: 0x00,
        0x05: 0x0b,
        0x06: 0x08,
        0x07: 0x02,
        0x08: 0x0e,
        0x09: 0x03,
        0x0a: 0x05,
        0x0b: 0x04,
        0x0c: 0x22,
        0x0d: 0x26,
        0x0e: 0x28,
        0x0f: 0x25,
        0x10: 0x2e,
        0x11: 0x2d,
        0x12: 0x1f,
        0x13: 0x23,
        0x14: 0x0c,
        0x15: 0x0f,
        0x16: 0x01,
        0x17: 0x11,
        0x18: 0x20,
        0x19: 0x09,
        0x1a: 0x0d,
        0x1b: 0x07,
        0x1c: 0x10,
        0x1d: 0x06,
        0x1e: 0x12,
        0x1f: 0x13,
        0x20: 0x14,
        0x21: 0x15,
        0x22: 0x17,
        0x23: 0x16,
        0x24: 0x1a,
        0x25: 0x1c,
        0x26: 0x19,
        0x27: 0x1d,
        0x28: 0x24,
        0x29: 0x35,
        0x2a: 0x33,
        0x2b: 0x30,
        0x2c: 0x31,
        0x2d: 0x1b,
        0x2e: 0x18,
        0x2f: 0x21,
        0x30: 0x1e,
        0x31: 0x2a,
        0x33: 0x29,
        0x34: 0x27,
        0x35: 0x32,
        0x36: 0x2b,
        0x37: 0x2f,
        0x38: 0x2c,
        0x39: 0x39,
        0x3a: 0x7a,
        0x3b: 0x78,
        0x3c: 0x63,
        0x3d: 0x76,
        0x3e: 0x60,
        0x3f: 0x61,
        0x40: 0x62,
        0x41: 0x64,
        0x42: 0x65,
        0x43: 0x6d,
        0x44: 0x67,
        0x45: 0x6f,
        0x49: 0x72,
        0x4a: 0x73,
        0x4b: 0x74,
        0x4c: 0x75,
        0x4d: 0x77,
        0x4e: 0x79,
        0x4f: 0x7c,
        0x50: 0x7b,
        0x51: 0x7d,
        0x52: 0x7e,
        0xe0: 0x3b,
        0xe1: 0x38,
        0xe2: 0x3a,
        0xe3: 0x37,
        0xe4: 0x3e,
        0xe5: 0x3c,
        0xe6: 0x3d,
        0xe7: 0x36,
    ]
}
