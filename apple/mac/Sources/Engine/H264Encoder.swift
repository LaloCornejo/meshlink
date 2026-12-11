import CoreMedia
import CoreVideo
import Foundation
import VideoToolbox

/// Encodes ScreenCaptureKit pixel buffers as H.264 Annex B access units.
final class H264Encoder {
    private var session: VTCompressionSession?
    private var width = 0
    private var height = 0
    private let bitrate: UInt32
    private let onFrame: (Data, Bool) -> Void

    init(bitrate: UInt32, onFrame: @escaping (Data, Bool) -> Void) {
        self.bitrate = max(bitrate, 500_000)
        self.onFrame = onFrame
    }

    func encode(_ pixelBuffer: CVPixelBuffer, pts: CMTime) {
        let currentWidth = CVPixelBufferGetWidth(pixelBuffer)
        let currentHeight = CVPixelBufferGetHeight(pixelBuffer)
        if session == nil || currentWidth != width || currentHeight != height {
            create(width: currentWidth, height: currentHeight)
        }
        guard let session else { return }
        VTCompressionSessionEncodeFrame(
            session,
            imageBuffer: pixelBuffer,
            presentationTimeStamp: pts,
            duration: .invalid,
            frameProperties: nil,
            sourceFrameRefcon: nil,
            infoFlagsOut: nil
        )
    }

    func stop() {
        if let session {
            VTCompressionSessionInvalidate(session)
        }
        session = nil
    }

    private func create(width: Int, height: Int) {
        stop()
        self.width = width
        self.height = height
        var created: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: kCFAllocatorDefault,
            width: Int32(width),
            height: Int32(height),
            codecType: kCMVideoCodecType_H264,
            encoderSpecification: nil,
            imageBufferAttributes: nil,
            compressedDataAllocator: nil,
            outputCallback: Self.callback,
            refcon: Unmanaged.passUnretained(self).toOpaque(),
            compressionSessionOut: &created
        )
        guard status == noErr, let created else { return }
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_RealTime,
            value: kCFBooleanTrue
        )
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_AverageBitRate,
            value: NSNumber(value: bitrate)
        )
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_ProfileLevel,
            value: kVTProfileLevel_H264_Main_AutoLevel
        )
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_AllowFrameReordering,
            value: kCFBooleanFalse
        )
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_ExpectedFrameRate,
            value: NSNumber(value: 15)
        )
        VTSessionSetProperty(
            created,
            key: kVTCompressionPropertyKey_MaxKeyFrameInterval,
            value: NSNumber(value: 15)
        )
        VTCompressionSessionPrepareToEncodeFrames(created)
        session = created
    }

    private static let callback: VTCompressionOutputCallback = {
        refcon, _, status, _, sampleBuffer in
        guard status == noErr, let refcon, let sampleBuffer else { return }
        let encoder = Unmanaged<H264Encoder>.fromOpaque(refcon).takeUnretainedValue()
        encoder.handle(sampleBuffer)
    }

    private func handle(_ sampleBuffer: CMSampleBuffer) {
        guard let format = CMSampleBufferGetFormatDescription(sampleBuffer),
              let block = CMSampleBufferGetDataBuffer(sampleBuffer)
        else {
            return
        }
        var sps = Data()
        var pps = Data()
        var headerLength: Int32 = 4
        var parameterPointer: UnsafePointer<UInt8>?
        var parameterSize = 0
        if CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            format,
            parameterSetIndex: 0,
            parameterSetPointerOut: &parameterPointer,
            parameterSetSizeOut: &parameterSize,
            parameterSetCountOut: nil,
            nalUnitHeaderLengthOut: &headerLength
        ) == noErr, let parameterPointer {
            sps = Data(bytes: parameterPointer, count: parameterSize)
        }
        if CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            format,
            parameterSetIndex: 1,
            parameterSetPointerOut: &parameterPointer,
            parameterSetSizeOut: &parameterSize,
            parameterSetCountOut: nil,
            nalUnitHeaderLengthOut: &headerLength
        ) == noErr, let parameterPointer {
            pps = Data(bytes: parameterPointer, count: parameterSize)
        }

        var length = 0
        var pointer: UnsafeMutablePointer<Int8>?
        guard CMBlockBufferGetDataPointer(
            block,
            atOffset: 0,
            lengthAtOffsetOut: nil,
            totalLengthOut: &length,
            dataPointerOut: &pointer
        ) == noErr, let pointer, length > 0
        else {
            return
        }

        var annex = Data()
        var offset = 0
        var keyframe = false
        while offset + 4 <= length {
            let raw = pointer.advanced(by: offset)
            let size = Int(raw[0]) << 24
                | Int(raw[1]) << 16
                | Int(raw[2]) << 8
                | Int(raw[3])
            guard size > 0, offset + 4 + size <= length else { break }
            let nal = Data(bytes: raw.advanced(by: 4), count: size)
            if let first = nal.first, first & 0x1F == 5 {
                keyframe = true
            }
            annex.append(contentsOf: [0, 0, 0, 1])
            annex.append(nal)
            offset += 4 + size
        }
        guard !annex.isEmpty else { return }
        if keyframe {
            var withParameters = Data()
            if !sps.isEmpty {
                withParameters.append(contentsOf: [0, 0, 0, 1])
                withParameters.append(sps)
            }
            if !pps.isEmpty {
                withParameters.append(contentsOf: [0, 0, 0, 1])
                withParameters.append(pps)
            }
            withParameters.append(annex)
            annex = withParameters
        }
        onFrame(annex, keyframe)
    }
}
