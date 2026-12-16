import AppKit
import Foundation
import MeshlinkKit

/// Assembles sealed MJPEG fragments and decodes frames off the main actor.
///
/// One dispatch per datagram on a background queue replaces one main-actor
/// task per datagram. The main actor receives finished images only.
final class MediaReceiver: @unchecked Sendable {
    private let queue = DispatchQueue(label: "meshlink.edge.media", qos: .userInitiated)
    private let onImage: (NSImage) -> Void
    private let onQuality: (UInt8) -> Void
    private var opener: MediaOpener
    private var frameBuffer = Data()
    private var frameTimestamp: UInt32 = 0
    private var hasFrameTimestamp = false
    private var lastFrameAt = Date()
    private var frameCounter = 0
    private var intervalTotal: TimeInterval = 0
    private var quality: UInt8
    private var enabled = true

    init(
        key: Data,
        quality: UInt8,
        onImage: @escaping (NSImage) -> Void,
        onQuality: @escaping (UInt8) -> Void
    ) {
        opener = MediaOpener(key: key)
        self.quality = quality
        self.onImage = onImage
        self.onQuality = onQuality
    }

    func receive(_ data: Data) {
        queue.async { [weak self] in
            self?.assemble(data)
        }
    }

    func reset(key: Data, quality: UInt8) {
        queue.async { [weak self] in
            guard let self else { return }
            self.opener = MediaOpener(key: key)
            self.frameBuffer.removeAll(keepingCapacity: true)
            self.hasFrameTimestamp = false
            self.lastFrameAt = Date()
            self.frameCounter = 0
            self.intervalTotal = 0
            self.quality = quality
            self.enabled = true
        }
    }

    func stop() {
        queue.async { [weak self] in
            self?.enabled = false
            self?.frameBuffer.removeAll(keepingCapacity: true)
        }
    }

    private func assemble(_ data: Data) {
        guard enabled, let (header, payload) = try? opener.open(data), header.kind == 0 else {
            return
        }
        if !hasFrameTimestamp || header.timestampMS != frameTimestamp {
            frameBuffer.removeAll(keepingCapacity: true)
            frameTimestamp = header.timestampMS
            hasFrameTimestamp = true
        }
        frameBuffer.append(payload)
        guard frameBuffer.count < 12_000_000 else {
            frameBuffer.removeAll(keepingCapacity: true)
            return
        }
        guard header.flags & 2 != 0 else { return }

        let jpeg = frameBuffer
        frameBuffer.removeAll(keepingCapacity: true)
        let now = Date()
        let interval = now.timeIntervalSince(lastFrameAt)
        lastFrameAt = now
        frameCounter += 1
        intervalTotal += interval

        guard let image = NSImage(data: jpeg) else { return }
        DispatchQueue.main.async { [onImage] in
            onImage(image)
        }

        guard frameCounter >= 30 else { return }
        let average = intervalTotal / Double(frameCounter)
        frameCounter = 0
        intervalTotal = 0
        let target = 1.0 / 24.0
        var next = quality
        if average > target * 1.8, quality > 25 {
            next = quality - 10
        } else if average < target * 1.15, quality < 70 {
            next = min(quality + 5, 70)
        }
        guard next != quality else { return }
        quality = next
        DispatchQueue.main.async { [onQuality] in
            onQuality(next)
        }
    }
}
