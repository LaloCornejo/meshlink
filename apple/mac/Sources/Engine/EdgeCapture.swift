import ApplicationServices
import CoreGraphics
import Foundation

enum EdgeEvent: Sendable {
    case enter(x: Double, y: Double)
    case move(x: Double, y: Double)
    case button(Int, Bool)
    case scroll(Int32, Int32)
    case key(UInt16, Bool)
    case exit
    case releaseAll
}

enum EdgeError: LocalizedError {
    case accessibility
    case tapFailed
    case tapTimeout
    case unsupportedEdge

    var errorDescription: String? {
        switch self {
        case .accessibility:
            "Accessibility permission is required for edge control."
        case .tapFailed:
            "The input tap could not be installed."
        case .tapTimeout:
            "The input tap did not start."
        case .unsupportedEdge:
            "Only the left and right edges are supported."
        }
    }
}

/// Active HID tap. Local events pass through. While the pointer is on the
/// neighbor, events are dropped and forwarded.
final class EdgeCapture: @unchecked Sendable {
    private let context: EdgeTapContext
    private let ready = DispatchSemaphore(value: 0)
    private var startupError: Error?
    private var tap: CFMachPort?
    private var runLoop: CFRunLoop?
    private var thread: Thread?

    init(side: ScreenEdge, bounds: CGRect, handler: @escaping (EdgeEvent) -> Void) {
        context = EdgeTapContext(side: side, bounds: bounds, handler: handler)
    }

    func start() throws {
        guard AXIsProcessTrusted() else { throw EdgeError.accessibility }

        let thread = Thread { [weak self] in
            self?.run()
        }
        thread.name = "meshlink.edge-tap"
        thread.stackSize = 1 << 20
        thread.start()
        self.thread = thread

        if ready.wait(timeout: .now() + 3) == .timedOut {
            throw EdgeError.tapTimeout
        }
        if let startupError {
            throw startupError
        }
    }

    func stop() {
        if let tap {
            CGEvent.tapEnable(tap: tap, enable: false)
            CFMachPortInvalidate(tap)
        }
        if let runLoop {
            CFRunLoopStop(runLoop)
        }
        tap = nil
        runLoop = nil
        thread = nil
    }

    private func run() {
        let types: [CGEventType] = [
            .mouseMoved,
            .leftMouseDragged,
            .rightMouseDragged,
            .otherMouseDragged,
            .leftMouseDown,
            .leftMouseUp,
            .rightMouseDown,
            .rightMouseUp,
            .otherMouseDown,
            .otherMouseUp,
            .scrollWheel,
            .keyDown,
            .keyUp,
            .flagsChanged,
        ]
        var mask: CGEventMask = 0
        for type in types {
            mask |= CGEventMask(1) << CGEventMask(type.rawValue)
        }

        guard let tap = CGEvent.tapCreate(
            tap: .cghidEventTap,
            place: .headInsertEventTap,
            options: .defaultTap,
            eventsOfInterest: mask,
            callback: edgeTapCallback,
            userInfo: Unmanaged.passUnretained(context).toOpaque()
        ) else {
            startupError = EdgeError.tapFailed
            ready.signal()
            return
        }

        self.tap = tap
        context.tap = tap
        guard let source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0) else {
            startupError = EdgeError.tapFailed
            ready.signal()
            return
        }

        let runLoop = CFRunLoopGetCurrent()
        self.runLoop = runLoop
        CFRunLoopAddSource(runLoop, source, .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
        ready.signal()
        CFRunLoopRun()
    }
}

private final class EdgeTapContext {
    let side: ScreenEdge
    let bounds: CGRect
    let handler: (EdgeEvent) -> Void
    var remote = false
    var entered = false
    var vx: CGFloat = 0
    var vy: CGFloat = 0.5
    var tap: CFMachPort?

    private static let usageByKeycode: [CGKeyCode: UInt16] = Dictionary(
        uniqueKeysWithValues: InputInjector.keycodes.map { ($0.value, $0.key) }
    )

    init(side: ScreenEdge, bounds: CGRect, handler: @escaping (EdgeEvent) -> Void) {
        self.side = side
        self.bounds = bounds
        self.handler = handler
    }

    func handle(type: CGEventType, event: CGEvent) -> Bool {
        if event.getIntegerValueField(.eventSourceUserData) == InputInjector.injectedMagic {
            return false
        }
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            if let tap {
                CGEvent.tapEnable(tap: tap, enable: true)
            }
            return false
        }

        switch type {
        case .mouseMoved, .leftMouseDragged, .rightMouseDragged, .otherMouseDragged:
            return handleMove(event: event)
        case .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp,
             .otherMouseDown, .otherMouseUp:
            guard remote else { return false }
            let number = Int(event.getIntegerValueField(.mouseEventButtonNumber))
            let down = type == .leftMouseDown || type == .rightMouseDown || type == .otherMouseDown
            handler(.button(min(max(number, 0), 2), down))
            return true
        case .scrollWheel:
            guard remote else { return false }
            let lineY = event.getIntegerValueField(.scrollWheelEventDeltaAxis1)
            let lineX = event.getIntegerValueField(.scrollWheelEventDeltaAxis2)
            let pointY = event.getIntegerValueField(.scrollWheelEventPointDeltaAxis1)
            let pointX = event.getIntegerValueField(.scrollWheelEventPointDeltaAxis2)

            // The Windows backend takes pixels and divides by 40. A wheel line
            // is 40 px. Trackpads report point deltas; keep at least one notch.
            var dy = lineY * 40
            var dx = lineX * 40
            if dy == 0, pointY != 0 {
                dy = pointY > 0 ? max(40, pointY) : min(-40, pointY)
            }
            if dx == 0, pointX != 0 {
                dx = pointX > 0 ? max(40, pointX) : min(-40, pointX)
            }
            guard dy != 0 || dx != 0 else { return true }
            handler(.scroll(Int32(clamping: dx), Int32(clamping: -dy)))
            return true
        case .keyDown, .keyUp:
            return handleKey(type: type, event: event)
        case .flagsChanged:
            return handleFlags(event: event)
        default:
            return false
        }
    }

    private func handleMove(event: CGEvent) -> Bool {
        let point = event.location
        if !remote {
            let atEdge: Bool = switch side {
            case .right: point.x >= bounds.maxX - 2
            case .left: point.x <= bounds.minX + 2
            case .top: point.y <= bounds.minY + 2
            case .bottom: point.y >= bounds.maxY - 2
            }
            guard atEdge else { return false }

            remote = true
            entered = false
            vx = ((point.x - bounds.minX) / bounds.width).clamped(to: 0 ... 1)
            vy = ((point.y - bounds.minY) / bounds.height).clamped(to: 0 ... 1)
            switch side {
            case .right: vx = 0
            case .left: vx = 1
            case .top: vy = 1
            case .bottom: vy = 0
            }
            handler(.enter(x: Double(vx), y: Double(vy)))
            return true
        }

        let dx = CGFloat(event.getIntegerValueField(.mouseEventDeltaX))
        let dy = CGFloat(event.getIntegerValueField(.mouseEventDeltaY))
        let nextX = vx + dx / bounds.width
        let nextY = vy + dy / bounds.height

        let inside: Bool = switch side {
        case .right: nextX > 0.03
        case .left: nextX < 0.97
        case .top: nextY < 0.97
        case .bottom: nextY > 0.03
        }
        if inside {
            entered = true
        }

        let atBoundary: Bool = switch side {
        case .right: nextX <= 0
        case .left: nextX >= 1
        case .top: nextY >= 1
        case .bottom: nextY <= 0
        }

        if entered && atBoundary {
            remote = false
            warpToLocalEdge()
            handler(.exit)
            return true
        }

        vx = nextX.clamped(to: 0 ... 1)
        vy = nextY.clamped(to: 0 ... 1)
        handler(.move(x: Double(vx), y: Double(vy)))
        return true
    }

    private func handleKey(type: CGEventType, event: CGEvent) -> Bool {
        guard remote else { return false }
        let raw = event.getIntegerValueField(.keyboardEventKeycode)
        guard let code = UInt16(exactly: raw) else { return true }

        let flags = event.flags
        if type == .keyDown,
           code == 0x35,
           flags.contains(.maskControl),
           flags.contains(.maskAlternate)
        {
            remote = false
            warpToLocalEdge()
            handler(.releaseAll)
            return true
        }

        // Home shortcut: release and return to the local desktop center.
        if type == .keyDown,
           code == 0x04,
           flags.contains(.maskControl),
           flags.contains(.maskAlternate)
        {
            remote = false
            CGWarpMouseCursorPosition(CGPoint(x: bounds.midX, y: bounds.midY))
            handler(.releaseAll)
            return true
        }

        if let usage = Self.usageByKeycode[code] {
            handler(.key(usage, type == .keyDown))
        }
        return true
    }

    private func handleFlags(event: CGEvent) -> Bool {
        guard remote else { return false }
        let raw = event.getIntegerValueField(.keyboardEventKeycode)
        guard let code = UInt16(exactly: raw) else { return true }
        let flags = event.flags

        let mapped: (UInt16, Bool)?
        switch code {
        case 0x37, 0x36:
            mapped = (0xE3, flags.contains(.maskCommand))
        case 0x38, 0x3C:
            mapped = (0xE1, flags.contains(.maskShift))
        case 0x3A, 0x3D:
            mapped = (0xE2, flags.contains(.maskAlternate))
        case 0x3B, 0x3E:
            mapped = (0xE0, flags.contains(.maskControl))
        case 0x39:
            mapped = (0x39, true)
        default:
            mapped = nil
        }

        if let (usage, down) = mapped {
            handler(.key(usage, down))
        }
        return true
    }

    private func warpToLocalEdge() {
        let x: CGFloat
        let y: CGFloat
        switch side {
        case .right:
            x = bounds.maxX - 4
            y = bounds.minY + vy * bounds.height
        case .left:
            x = bounds.minX + 4
            y = bounds.minY + vy * bounds.height
        case .top:
            x = bounds.minX + vx * bounds.width
            y = bounds.minY + 4
        case .bottom:
            x = bounds.minX + vx * bounds.width
            y = bounds.maxY - 4
        }
        CGWarpMouseCursorPosition(CGPoint(x: x, y: y))
    }
}

private func edgeTapCallback(
    proxy: CGEventTapProxy,
    type: CGEventType,
    event: CGEvent,
    userInfo: UnsafeMutableRawPointer?
) -> Unmanaged<CGEvent>? {
    guard let userInfo else {
        return Unmanaged.passUnretained(event)
    }
    let context = Unmanaged<EdgeTapContext>.fromOpaque(userInfo).takeUnretainedValue()
    return context.handle(type: type, event: event)
        ? nil
        : Unmanaged.passUnretained(event)
}

private extension Comparable {
    func clamped(to range: ClosedRange<Self>) -> Self {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
