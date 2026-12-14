import AppKit
import Foundation

/// Text or PNG snapshot used by automatic clipboard sync.
struct ClipboardPayload {
    let kind: String
    let data: Data

    static func read(_ pasteboard: NSPasteboard = .general) -> ClipboardPayload? {
        let text = pasteboard.string(forType: .string) ?? ""
        if !text.isEmpty {
            return ClipboardPayload(kind: "text", data: Data(text.utf8))
        }
        if let png = pasteboard.data(forType: .png) {
            return ClipboardPayload(kind: "png", data: png)
        }
        if let tiff = pasteboard.data(forType: .tiff),
           let rep = NSBitmapImageRep(data: tiff),
           let png = rep.representation(using: .png, properties: [:])
        {
            return ClipboardPayload(kind: "png", data: png)
        }
        return nil
    }
}

/// Watches the Mac pasteboard for one controller session and pushes local
/// changes. Remote writes call `suppress()` so they do not echo back.
@MainActor
final class ClipboardWatcher {
    private let channel: ServerSealedChannel
    private var lastChange = 0
    private var task: Task<Void, Never>?

    init(channel: ServerSealedChannel) {
        self.channel = channel
    }

    func start() {
        lastChange = NSPasteboard.general.changeCount
        task?.cancel()
        task = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 500_000_000)
                guard !Task.isCancelled, let self else { return }
                let pasteboard = NSPasteboard.general
                let change = pasteboard.changeCount
                guard change != self.lastChange else { continue }
                self.lastChange = change
                guard let payload = ClipboardPayload.read(pasteboard) else { continue }
                let out = OutClipboardData(
                    kind: payload.kind,
                    data: payload.data.base64EncodedString()
                )
                if let data = try? Wire.encode(out) {
                    try? await self.channel.send(data)
                }
            }
        }
    }

    func suppress() {
        lastChange = NSPasteboard.general.changeCount
    }

    func stop() {
        task?.cancel()
        task = nil
    }
}
