import AVFoundation
import CoreImage
import CoreMedia
import MeshlinkKit

/// Renders the center of the camera image and hands it to `VisualCodeCapture`.
final class VisualScanner: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let queue = DispatchQueue(label: "meshlink.visual.scan", qos: .userInitiated)
    var onLink: ((String) -> Void)?

    private let context = CIContext(options: [.useSoftwareRenderer: false])
    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private var capture = VisualCodeCapture()
    private var lastProcess: CFTimeInterval = 0
    private var stopped = false

    private static let side = 360

    func reset() {
        queue.async { [weak self] in
            guard let self else { return }
            self.capture.reset()
            self.stopped = false
            self.lastProcess = 0
        }
    }

    func stop() {
        queue.async { [weak self] in self?.stopped = true }
    }

    func captureOutput(
        _ output: AVCaptureOutput,
        didOutput sampleBuffer: CMSampleBuffer,
        from connection: AVCaptureConnection
    ) {
        guard !stopped else { return }
        let now = CACurrentMediaTime()
        guard now - lastProcess >= 1.0 / 16.0 else { return }
        lastProcess = now
        guard let pixel = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }

        let image = CIImage(cvPixelBuffer: pixel)
        let extent = image.extent
        let cropSide = min(extent.width, extent.height) * 0.60
        guard cropSide > 1 else { return }
        let crop = CGRect(
            x: extent.midX - cropSide / 2,
            y: extent.midY - cropSide / 2,
            width: cropSide,
            height: cropSide
        )
        let side = CGFloat(Self.side)
        let scaled = image
            .cropped(to: crop)
            .transformed(by: CGAffineTransform(translationX: -crop.minX, y: -crop.minY))
            .transformed(by: CGAffineTransform(scaleX: side / cropSide, y: side / cropSide))
        var buffer = [UInt8](repeating: 0, count: Self.side * Self.side * 4)
        buffer.withUnsafeMutableBytes { raw in
            guard let base = raw.baseAddress else { return }
            self.context.render(
                scaled,
                toBitmap: base,
                rowBytes: Self.side * 4,
                bounds: CGRect(x: 0, y: 0, width: side, height: side),
                format: .RGBA8,
                colorSpace: self.colorSpace
            )
        }
        if let link = capture.process(rgba: buffer, side: Self.side) {
            stopped = true
            DispatchQueue.main.async { [weak self] in self?.onLink?(link) }
        }
    }
}
