import AppKit
import CoreImage
import CoreMedia
import Foundation
import ScreenCaptureKit

/// Captures one display with ScreenCaptureKit and streams MJPEG fragments.
final class ScreenSender: NSObject, SCStreamOutput, @unchecked Sendable {
    private let udp: UDPServer
    private let sealer: MediaSealer
    private let queue = DispatchQueue(label: "meshlink.screen")
    private let context = CIContext()
    private var stream: SCStream?
    private var sequence: UInt32 = 1
    private var quality: UInt8 = 55
    private var running = false

    init(udp: UDPServer, key: Data) {
        self.udp = udp
        self.sealer = MediaSealer(key: key)
    }

    func start(fps: UInt8, quality: UInt8, display index: UInt8 = 0) {
        stop()
        running = true
        self.quality = quality
        let interval = CMTime(value: 1, timescale: CMTimeScale(max(fps, 1)))
        Task {
            do {
                let content = try await SCShareableContent.excludingDesktopWindows(
                    false,
                    onScreenWindowsOnly: true
                )
                let wanted = Int(index)
                guard let display = content.displays.indices.contains(wanted)
                    ? content.displays[wanted]
                    : content.displays.first
                else {
                    return
                }
                let filter = SCContentFilter(display: display, excludingWindows: [])
                let configuration = SCStreamConfiguration()
                configuration.width = display.width
                configuration.height = display.height
                configuration.minimumFrameInterval = interval
                configuration.queueDepth = 3
                configuration.pixelFormat = kCVPixelFormatType_32BGRA
                configuration.showsCursor = true
                let stream = SCStream(
                    filter: filter,
                    configuration: configuration,
                    delegate: nil
                )
                try stream.addStreamOutput(
                    self,
                    type: .screen,
                    sampleHandlerQueue: queue
                )
                try await stream.startCapture()
                self.stream = stream
            } catch {
                NSLog("meshlink screen stream failed: %@", error.localizedDescription)
            }
        }
    }

    func stop() {
        running = false
        let stream = self.stream
        self.stream = nil
        Task {
            try? await stream?.stopCapture()
        }
    }

    func stream(
        _ stream: SCStream,
        didOutputSampleBuffer sampleBuffer: CMSampleBuffer,
        of type: SCStreamOutputType
    ) {
        guard running, type == .screen, let buffer = CMSampleBufferGetImageBuffer(sampleBuffer) else {
            return
        }
        let image = CIImage(cvPixelBuffer: buffer)
        guard let cgImage = context.createCGImage(image, from: image.extent) else {
            return
        }
        let rep = NSBitmapImageRep(cgImage: cgImage)
        let factor = CGFloat(max(10, min(quality, 90))) / 100
        guard let jpeg = rep.representation(
            using: .jpeg,
            properties: [.compressionFactor: factor]
        ) else {
            return
        }
        let timestamp = UInt32(truncatingIfNeeded: UInt64(Date().timeIntervalSince1970 * 1000))
        var offset = 0
        while offset < jpeg.count, running {
            let end = min(offset + 1_200, jpeg.count)
            let last: UInt8 = end == jpeg.count ? 2 : 0
            guard let datagram = sealer.seal(
                sequence: sequence,
                timestampMS: timestamp,
                flags: last,
                kind: 0,
                payload: jpeg.subdata(in: offset ..< end)
            ) else {
                return
            }
            udp.sendMedia(datagram)
            sequence &+= 1
            if sequence == 0 {
                sequence = 1
            }
            offset = end
        }
    }
}
