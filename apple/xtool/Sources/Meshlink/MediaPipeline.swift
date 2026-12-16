import Foundation
import MeshlinkKit

/// Opens and assembles media fragments off the main thread.
final class MediaPipeline: @unchecked Sendable {
    private let lock = NSLock()
    private let key: Data
    private var opener: MediaOpener
    private var frameBuffer = Data()
    private var frameTimestamp: UInt32 = 0
    private var hasTimestamp = false
    var onFrame: ((UInt8, UInt32, Data) -> Void)?

    init(key: Data) {
        self.key = key
        self.opener = MediaOpener(key: key)
    }

    func reset() {
        lock.lock()
        opener = MediaOpener(key: key)
        frameBuffer.removeAll(keepingCapacity: true)
        hasTimestamp = false
        lock.unlock()
    }

    func ingest(_ data: Data) {
        var complete: Data?
        var kind: UInt8 = 0
        var timestamp: UInt32 = 0
        lock.lock()
        if let (header, payload) = try? opener.open(data) {
            if !hasTimestamp || header.timestampMS != frameTimestamp {
                frameBuffer.removeAll(keepingCapacity: true)
                frameTimestamp = header.timestampMS
                hasTimestamp = true
            }
            frameBuffer.append(payload)
            if frameBuffer.count > 12_000_000 {
                frameBuffer.removeAll(keepingCapacity: true)
            } else if header.flags & 2 != 0 {
                complete = frameBuffer
                kind = header.kind
                timestamp = header.timestampMS
                frameBuffer.removeAll(keepingCapacity: true)
            }
        }
        lock.unlock()
        if let complete {
            onFrame?(kind, timestamp, complete)
        }
    }
}
