import CoreGraphics
import Foundation

/// Sends pointer samples straight from the event tap thread.
///
/// Pointer moves are frequent and latency sensitive. Routing them through the
/// main actor makes them wait for SwiftUI work, which reaches the target as
/// bursts. Leases, buttons, and keys still go through the main actor.
final class EdgeMoveSender: @unchecked Sendable {
    private let udp: EdgeUDPSender
    private let display: UInt8
    private let lock = NSLock()
    private var owning = false
    private var cursorX: UInt16 = 0
    private var cursorY: UInt16 = 32_768
    private var lastX: UInt16 = .max
    private var lastY: UInt16 = .max

    init(udp: EdgeUDPSender, display: UInt8) {
        self.udp = udp
        self.display = display
    }

    func setOwning(_ owns: Bool) {
        lock.lock()
        owning = owns
        if !owns {
            lastX = .max
            lastY = .max
        }
        lock.unlock()
    }

    /// Called on the tap thread, once per raw pointer sample.
    func move(x: UInt16, y: UInt16) {
        lock.lock()
        cursorX = x
        cursorY = y
        let send = owning && (x != lastX || y != lastY)
        if send {
            lastX = x
            lastY = y
        }
        lock.unlock()
        guard send else { return }
        udp.sendMove(display: display, x: x, y: y)
    }

    /// Send one sample even if it repeats, then keep tracking from it.
    func jump(x: UInt16, y: UInt16) {
        lock.lock()
        cursorX = x
        cursorY = y
        let send = owning
        lastX = x
        lastY = y
        lock.unlock()
        guard send else { return }
        udp.sendMove(display: display, x: x, y: y)
    }

    func cursor() -> (x: UInt16, y: UInt16) {
        lock.lock()
        defer { lock.unlock() }
        return (cursorX, cursorY)
    }

    static func normalized(_ value: Double) -> UInt16 {
        UInt16(min(max(value, 0), 1) * 65_535)
    }
}
