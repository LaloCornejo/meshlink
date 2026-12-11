import AVFoundation
import CryptoKit
import Foundation
import MeshlinkKit
import SwiftUI
import UIKit

enum HIDUsage {
    static let delete: UInt16 = 0x2A
    static let returnKey: UInt16 = 0x28
    static let space: UInt16 = 0x2C
    static let escape: UInt16 = 0x29
    static let tab: UInt16 = 0x2B
    static let left: UInt16 = 0x50
    static let right: UInt16 = 0x4F
    static let up: UInt16 = 0x52
    static let down: UInt16 = 0x51
    static let home: UInt16 = 0x4A
    static let end: UInt16 = 0x4D
    static let pageUp: UInt16 = 0x4B
    static let pageDown: UInt16 = 0x4E
    static let shift: UInt16 = 0xE1
    static let control: UInt16 = 0xE0
    static let option: UInt16 = 0xE2
    static let command: UInt16 = 0xE3
}

/// Sends pointer, key, and text events to the authenticated target.
@MainActor
final class RemoteInputModel: ObservableObject {
    let peer: PeerRecord

    @Published private(set) var armed: Set<UInt16> = []
    @Published private(set) var cursor = CGPoint(x: 0.5, y: 0.5)
    @Published private(set) var notice: String?
    @Published private(set) var connected = true
    @Published private(set) var frame: UIImage?

    private let control: SealedChannel
    private let udp: UDPInputSender
    private let mediaKey: Data
    private let h264Decoder = H264Decoder()
    private let useH264: Bool
    private var mediaOpener: MediaOpener
    private let feedback = UIImpactFeedbackGenerator(style: .light)
    private var frameBuffer = Data()
    private var frameTimestamp: UInt32 = 0
    private var hasFrameTimestamp = false
    private var currentQuality: UInt8 = 55
    private var lastFrameAt = Date()
    private var lastVideoFrameAt = Date()
    private var videoWatchdog: Task<Void, Never>?
    private var frameCounter = 0
    private var frameIntervalTotal: TimeInterval = 0
    private var hardwareModifiers: Set<UInt16> = []
    private var keepalive: Task<Void, Never>?
    private var reader: Task<Void, Never>?
    private var leaseTask: Task<Void, Never>?
    private var lease: UInt64 = 0
    private var ownsLease = false
    private var lastGrant = Date()
    private var pending: [String] = []
    private var waiters: [CheckedContinuation<String?, Never>] = []

    init(remote: RemoteSession) {
        self.peer = remote.peer
        self.control = remote.control
        self.udp = UDPInputSender(host: remote.peer.host, key: remote.inputKey)
        self.mediaKey = remote.mediaKey
        self.useH264 = remote.capabilities & 0b100 != 0
        self.mediaOpener = MediaOpener(key: remote.mediaKey)
        self.udp.onMedia = { [weak self] data in
            Task { @MainActor in
                self?.ingestMedia(data)
            }
        }
        self.udp.start()
        self.feedback.prepare()
        self.h264Decoder.onNeedsRestart = { [weak self] in
            self?.restartVideoForRecovery()
        }
        startVideo(quality: 55)
        startVideoWatchdog()
        startKeepalive()
        startLease()
    }

    func stop() {
        keepalive?.cancel()
        keepalive = nil
        reader?.cancel()
        reader = nil
        leaseTask?.cancel()
        leaseTask = nil
        videoWatchdog?.cancel()
        videoWatchdog = nil
        if ownsLease, lease != 0 {
            let ending = lease
            Task {
                try? await control.send(try WireCodec.encode(LeaseReleaseOut(lease: ending)))
            }
        }
        ownsLease = false
        frame = nil
        h264Decoder.reset()
        frameBuffer.removeAll()
        Task {
            try? await control.send(try WireCodec.encode(VideoStopOut()))
        }
        for waiter in waiters {
            waiter.resume(returning: nil)
        }
        waiters.removeAll()
        pending.removeAll()
        udp.stop()
    }

    private func startLease() {
        lease = UInt64(Date().timeIntervalSince1970 * 1000)
        lastGrant = Date()
        reader = Task { [weak self] in
            while !Task.isCancelled {
                guard let self else { return }
                do {
                    let text = try await self.control.receive()
                    guard let envelope = try? WireCodec.decode(Envelope.self, from: text) else {
                        continue
                    }
                    switch envelope.t {
                    case "lease_grant":
                        let grant = try WireCodec.decode(LeaseGrantIn.self, from: text)
                        guard grant.lease == self.lease else { continue }
                        self.ownsLease = true
                        self.lastGrant = Date()
                        self.udp.sendMove(
                            display: 0,
                            x: self.normalized(self.cursor.x),
                            y: self.normalized(self.cursor.y)
                        )
                        if self.notice?.contains("pointer") == true {
                            self.notice = nil
                        }
                    case "lease_denied":
                        let denied = try WireCodec.decode(LeaseDeniedIn.self, from: text)
                        guard denied.lease == self.lease else { continue }
                        self.lostLease()
                        self.notice = "Another device is using the pointer."
                    case "lease_revoke":
                        let revoke = try WireCodec.decode(LeaseRevokeIn.self, from: text)
                        guard revoke.lease == self.lease else { continue }
                        self.lostLease()
                        self.notice = "The pointer returned to the computer."
                    default:
                        self.push(text)
                    }
                } catch {
                    self.connectionLost()
                    return
                }
            }
        }
        leaseTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, !Task.isCancelled, self.ownsLease else { continue }
                if Date().timeIntervalSince(self.lastGrant) > 3 {
                    self.lostLease()
                    self.notice = "The pointer lease timed out."
                    continue
                }
                try? await self.control.send(
                    try WireCodec.encode(LeaseRequestOut(lease: self.lease))
                )
            }
        }
        Task { [weak self] in
            guard let self else { return }
            try? await self.control.send(
                try WireCodec.encode(LeaseRequestOut(lease: self.lease))
            )
        }
    }

    private func startVideo(quality: UInt8) {
        currentQuality = quality
        mediaOpener = MediaOpener(key: mediaKey)
        h264Decoder.reset()
        frameBuffer.removeAll()
        hasFrameTimestamp = false
        lastFrameAt = Date()
        lastVideoFrameAt = Date()
        frameCounter = 0
        frameIntervalTotal = 0
        udp.sendMove(
            display: 0,
            x: normalized(cursor.x),
            y: normalized(cursor.y)
        )
        let codec = useH264 ? "h264" : "mjpeg"
        Task {
            try? await control.send(
                try WireCodec.encode(VideoStartOut(fps: 15, quality: quality, codec: codec))
            )
        }
    }

    var showsH264: Bool { useH264 }
    var videoLayer: AVSampleBufferDisplayLayer { h264Decoder.layer }

    private func ingestMedia(_ data: Data) {
        guard let (header, payload) = try? mediaOpener.open(data) else {
            return
        }
        if !hasFrameTimestamp || header.timestampMS != frameTimestamp {
            frameBuffer.removeAll(keepingCapacity: true)
            frameTimestamp = header.timestampMS
            hasFrameTimestamp = true
        }
        frameBuffer.append(payload)
        guard frameBuffer.count < 12_000_000 else {
            frameBuffer.removeAll()
            return
        }
        if header.flags & 2 != 0 {
            lastVideoFrameAt = Date()
            if header.kind == 1 {
                h264Decoder.decode(frameBuffer, timestampMS: frameTimestamp)
            } else if let image = UIImage(data: frameBuffer) {
                frame = image
            }
            frameBuffer.removeAll(keepingCapacity: true)
            let now = Date()
            let interval = now.timeIntervalSince(lastFrameAt)
            lastFrameAt = now
            frameCounter += 1
            frameIntervalTotal += interval
            if frameCounter >= 30 {
                let average = frameIntervalTotal / Double(frameCounter)
                frameCounter = 0
                frameIntervalTotal = 0
                if average > 0.12, currentQuality > 25 {
                    startVideo(quality: currentQuality - 10)
                } else if average < 0.07, currentQuality < 70 {
                    startVideo(quality: min(currentQuality + 5, 70))
                }
            }
        }
    }

    private func startVideoWatchdog() {
        videoWatchdog?.cancel()
        videoWatchdog = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, !Task.isCancelled, self.useH264 else { continue }
                if Date().timeIntervalSince(self.lastVideoFrameAt) > 1.6 {
                    self.restartVideoForRecovery()
                }
            }
        }
    }

    private func restartVideoForRecovery() {
        guard useH264 else { return }
        startVideo(quality: currentQuality)
    }

    private func lostLease() {
        ownsLease = false
        armed.removeAll()
        hardwareModifiers.removeAll()
    }

    private func startKeepalive() {
        keepalive = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 5_000_000_000)
                guard let self, !Task.isCancelled else { return }
                let stamp = UInt64(Date().timeIntervalSince1970 * 1000)
                do {
                    try await self.control.send(try WireCodec.encode(PingOut(tsMS: stamp)))
                } catch {
                    self.connectionLost()
                    return
                }
            }
        }
    }

    private func connectionLost() {
        connected = false
        notice = "Connection lost. Go back and reconnect."
    }

    // MARK: Pointer

    func move(by delta: CGSize, in size: CGSize) {
        guard ownsLease, size.width > 1, size.height > 1 else { return }
        let sensitivity: CGFloat = 1.7
        cursor.x = min(max(cursor.x + delta.width / size.width * sensitivity, 0), 1)
        cursor.y = min(max(cursor.y + delta.height / size.height * sensitivity, 0), 1)
        udp.sendMove(display: 0, x: normalized(cursor.x), y: normalized(cursor.y))
    }

    func click(button: UInt8) {
        sendButton(button: button, down: true)
        sendButton(button: button, down: false)
        feedback.impactOccurred()
    }

    func dragDown() {
        sendButton(button: 0, down: true)
        feedback.impactOccurred()
    }

    func dragUp() {
        sendButton(button: 0, down: false)
    }

    func scroll(by delta: CGSize) {
        let dx = Int32(clamping: Int(delta.width))
        let dy = Int32(clamping: Int(-delta.height))
        guard dx != 0 || dy != 0 else { return }
        send(ScrollEventOut(display: 0, dx: dx, dy: dy))
    }

    private func sendButton(button: UInt8, down: Bool) {
        send(
            ButtonEventOut(
                button: button,
                down: down,
                display: 0,
                x: normalized(cursor.x),
                y: normalized(cursor.y)
            )
        )
    }

    private func normalized(_ value: CGFloat) -> UInt16 {
        UInt16(min(max(value, 0), 1) * 65_535)
    }

    // MARK: Keyboard

    func tapKey(_ usage: UInt16) {
        sendKey(usage, down: true)
        sendKey(usage, down: false)
        releaseArmed()
        feedback.impactOccurred()
    }

    func toggleModifier(_ usage: UInt16) {
        if armed.contains(usage) {
            sendKey(usage, down: false)
            armed.remove(usage)
        } else {
            sendKey(usage, down: true)
            armed.insert(usage)
        }
        feedback.impactOccurred()
    }

    func sendText(_ text: String) {
        guard !text.isEmpty else { return }
        send(TextEventOut(text: text))
    }

    /// Handle a hardware keyboard event. Returns false when unhandled.
    func hardwareKey(_ press: KeyPress) -> Bool {
        guard let usage = Self.usage(for: press) else { return false }

        let desired = Self.modifierUsages(press.modifiers)
        for modifier in desired.subtracting(hardwareModifiers) {
            sendKey(modifier, down: true)
            hardwareModifiers.insert(modifier)
        }
        for modifier in hardwareModifiers.subtracting(desired) {
            sendKey(modifier, down: false)
            hardwareModifiers.remove(modifier)
        }

        switch press.phase {
        case .down, .repeat:
            sendKey(usage, down: true)
        case .up:
            sendKey(usage, down: false)
        default:
            break
        }
        return true
    }

    private func releaseArmed() {
        guard !armed.isEmpty else { return }
        for usage in armed {
            sendKey(usage, down: false)
        }
        armed.removeAll()
    }

    private func sendKey(_ usage: UInt16, down: Bool) {
        send(KeyEventOut(usage: usage, modifiers: 0, down: down))
    }

    private func send<T: Encodable>(_ value: T) {
        guard ownsLease, let json = try? WireCodec.encode(value) else { return }
        Task {
            do {
                try await control.send(json)
            } catch {
                connectionLost()
            }
        }
    }

    private func sendNow<T: Encodable>(_ value: T) async throws {
        try await control.send(try WireCodec.encode(value))
    }

    private func push(_ text: String) {
        if waiters.isEmpty {
            pending.append(text)
        } else {
            waiters.removeFirst().resume(returning: text)
        }
    }

    private func nextIncoming() async -> String? {
        if !pending.isEmpty {
            return pending.removeFirst()
        }
        return await withCheckedContinuation { continuation in
            waiters.append(continuation)
        }
    }

    private func receive<T: Decodable>(_ type: T.Type) async throws -> T {
        guard let text = await nextIncoming() else {
            throw PairingError.badLink
        }
        return try WireCodec.decode(type, from: text)
    }

    private func setNotice(_ text: String) {
        notice = text
        Task {
            try? await Task.sleep(nanoseconds: 3_000_000_000)
            if notice == text {
                notice = nil
            }
        }
    }

    // MARK: Clipboard and files

    func pushClipboard() {
        let text = UIPasteboard.general.string ?? ""
        let image = text.isEmpty ? UIPasteboard.general.image : nil
        guard !text.isEmpty || image != nil else {
            setNotice("Clipboard is empty.")
            return
        }
        let payload: ClipboardDataOut
        if !text.isEmpty {
            payload = ClipboardDataOut(
                kind: "text",
                data: Data(text.utf8).base64EncodedString()
            )
        } else if let png = image?.pngData() {
            payload = ClipboardDataOut(
                kind: "png",
                data: png.base64EncodedString()
            )
        } else {
            setNotice("Clipboard image cannot be encoded.")
            return
        }
        Task {
            do {
                try await sendNow(payload)
                setNotice("Clipboard sent.")
            } catch {
                setNotice(error.localizedDescription)
            }
        }
    }

    func pullClipboard() {
        Task {
            do {
                try await sendNow(ClipboardRequestOut(kind: "any"))
                let reply: ClipboardDataIn = try await receive(ClipboardDataIn.self)
                guard let data = Data(base64Encoded: reply.data) else {
                    throw PairingError.remote("Clipboard payload is malformed.")
                }
                if reply.kind == "png" {
                    guard let image = UIImage(data: data) else {
                        throw PairingError.remote("Clipboard image is invalid.")
                    }
                    UIPasteboard.general.image = image
                } else {
                    guard let text = String(data: data, encoding: .utf8) else {
                        throw PairingError.remote("Clipboard text is invalid.")
                    }
                    UIPasteboard.general.string = text
                }
                setNotice("Clipboard received.")
            } catch {
                setNotice(error.localizedDescription)
            }
        }
    }

    func sendFile(_ url: URL) {
        Task {
            do {
                let scoped = url.startAccessingSecurityScopedResource()
                defer {
                    if scoped {
                        url.stopAccessingSecurityScopedResource()
                    }
                }
                let data = try Data(contentsOf: url)
                let digest = SHA256.hash(data: data)
                    .map { String(format: "%02x", $0) }
                    .joined()
                let transferID = UInt64(Date().timeIntervalSince1970 * 1000)

                try await sendNow(
                    FileOfferOut(
                        transferID: transferID,
                        name: url.lastPathComponent,
                        size: UInt64(data.count),
                        sha256: digest
                    )
                )

                var offset: UInt64 = 0
                while true {
                    let reply: FileAcceptIn = try await receive(FileAcceptIn.self)
                    if reply.transferID == transferID {
                        offset = reply.offset
                        break
                    }
                }

                var cursor = Int(offset)
                while cursor < data.count {
                    let end = min(cursor + 262_144, data.count)
                    try await sendNow(
                        FileChunkOut(
                            transferID: transferID,
                            offset: UInt64(cursor),
                            data: data[cursor ..< end].base64EncodedString()
                        )
                    )
                    cursor = end
                }

                try await sendNow(FileDoneOut(transferID: transferID, sha256: digest))
                while true {
                    let done: FileDoneIn = try await receive(FileDoneIn.self)
                    if done.transferID == transferID {
                        setNotice("File sent, checksum verified.")
                        break
                    }
                }
            } catch {
                setNotice(error.localizedDescription)
            }
        }
    }

    // MARK: Mapping

    static func modifierUsages(_ modifiers: EventModifiers) -> Set<UInt16> {
        var result: Set<UInt16> = []
        if modifiers.contains(.shift) { result.insert(HIDUsage.shift) }
        if modifiers.contains(.control) { result.insert(HIDUsage.control) }
        if modifiers.contains(.option) { result.insert(HIDUsage.option) }
        if modifiers.contains(.command) { result.insert(HIDUsage.command) }
        return result
    }

    static func usage(for press: KeyPress) -> UInt16? {
        switch press.key {
        case .return: return HIDUsage.returnKey
        case .space: return HIDUsage.space
        case .delete: return HIDUsage.delete
        case .escape: return HIDUsage.escape
        case .tab: return HIDUsage.tab
        case .leftArrow: return HIDUsage.left
        case .rightArrow: return HIDUsage.right
        case .upArrow: return HIDUsage.up
        case .downArrow: return HIDUsage.down
        case .home: return HIDUsage.home
        case .end: return HIDUsage.end
        case .pageUp: return HIDUsage.pageUp
        case .pageDown: return HIDUsage.pageDown
        default: break
        }
        return characterMap[press.characters.lowercased()]
    }

    static let characterMap: [String: UInt16] = [
        "a": 0x04, "b": 0x05, "c": 0x06, "d": 0x07, "e": 0x08,
        "f": 0x09, "g": 0x0A, "h": 0x0B, "i": 0x0C, "j": 0x0D,
        "k": 0x0E, "l": 0x0F, "m": 0x10, "n": 0x11, "o": 0x12,
        "p": 0x13, "q": 0x14, "r": 0x15, "s": 0x16, "t": 0x17,
        "u": 0x18, "v": 0x19, "w": 0x1A, "x": 0x1B, "y": 0x1C,
        "z": 0x1D,
        "1": 0x1E, "2": 0x1F, "3": 0x20, "4": 0x21, "5": 0x22,
        "6": 0x23, "7": 0x24, "8": 0x25, "9": 0x26, "0": 0x27,
        " ": 0x2C, "-": 0x2D, "=": 0x2E, "[": 0x2F, "]": 0x30,
        "\\": 0x31, ";": 0x33, "'": 0x34, "`": 0x35, ",": 0x36,
        ".": 0x37, "/": 0x38,
    ]
}
