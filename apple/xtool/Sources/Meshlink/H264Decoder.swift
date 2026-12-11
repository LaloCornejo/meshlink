import AVFoundation
import CoreMedia
import Foundation
import UIKit

/// Decodes Annex B H.264 access units into an AVSampleBufferDisplayLayer.
final class H264Decoder {
    let layer = AVSampleBufferDisplayLayer()
    private var format: CMVideoFormatDescription?
    private var sps: Data?
    private var pps: Data?
    private var firstTimestamp: UInt32?
    private var cachedFormat: CMVideoFormatDescription?
    private var cachedSPS: Data?
    private var cachedPPS: Data?
    var onNeedsRestart: (() -> Void)?

    init() {
        layer.videoGravity = .resizeAspect
        layer.backgroundColor = UIColor.black.cgColor
    }

    func reset() {
        format = nil
        sps = nil
        pps = nil
        firstTimestamp = nil
        cachedFormat = nil
        cachedSPS = nil
        cachedPPS = nil
        layer.flush()
    }

    func decode(_ annex: Data, timestampMS: UInt32) {
        let nals = Self.nals(from: annex)
        for nal in nals {
            guard let type = nal.first.map({ $0 & 0x1F }) else { continue }
            if type == 7 { sps = nal }
            if type == 8 { pps = nal }
        }
        guard let sps, let pps else { return }
        if cachedFormat == nil || cachedSPS != sps || cachedPPS != pps {
            cachedFormat = Self.makeFormat(sps: sps, pps: pps)
            cachedSPS = sps
            cachedPPS = pps
        }
        guard let format = cachedFormat else { return }
        self.format = format

        var avcc = Data()
        for nal in nals {
            guard let type = nal.first.map({ $0 & 0x1F }), type != 7, type != 8 else {
                continue
            }
            var length = UInt32(nal.count).bigEndian
            avcc.append(Data(bytes: &length, count: 4))
            avcc.append(nal)
        }
        guard !avcc.isEmpty else { return }

        var block: CMBlockBuffer?
        guard CMBlockBufferCreateWithMemoryBlock(
            allocator: kCFAllocatorDefault,
            memoryBlock: nil,
            blockLength: avcc.count,
            blockAllocator: kCFAllocatorDefault,
            customBlockSource: nil,
            offsetToData: 0,
            dataLength: avcc.count,
            flags: 0,
            blockBufferOut: &block
        ) == kCMBlockBufferNoErr, let block else {
            return
        }
        avcc.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            _ = CMBlockBufferReplaceDataBytes(
                with: base,
                blockBuffer: block,
                offsetIntoDestination: 0,
                dataLength: avcc.count
            )
        }

        var sample: CMSampleBuffer?
        if firstTimestamp == nil || timestampMS < firstTimestamp! {
            firstTimestamp = timestampMS
        }
        let delta = timestampMS &- (firstTimestamp ?? timestampMS)
        var timing = CMSampleTimingInfo(
            duration: .invalid,
            presentationTimeStamp: CMTime(value: Int64(delta), timescale: 1_000),
            decodeTimeStamp: .invalid
        )
        var size = avcc.count
        guard CMSampleBufferCreateReady(
            allocator: kCFAllocatorDefault,
            dataBuffer: block,
            formatDescription: format,
            sampleCount: 1,
            sampleTimingEntryCount: 1,
            sampleTimingArray: &timing,
            sampleSizeEntryCount: 1,
            sampleSizeArray: &size,
            sampleBufferOut: &sample
        ) == noErr, let sample else {
            return
        }
        if layer.status == .failed {
            layer.flush()
        }
        CMSetAttachment(
            sample,
            key: kCMSampleAttachmentKey_DisplayImmediately,
            value: kCFBooleanTrue,
            attachmentMode: kCMAttachmentMode_ShouldNotPropagate
        )
        layer.enqueue(sample)
        if layer.status == .failed || layer.requiresFlushToResumeDecoding {
            layer.flush()
            onNeedsRestart?()
        }
    }

    private static func makeFormat(sps: Data, pps: Data) -> CMVideoFormatDescription? {
        var format: CMVideoFormatDescription?
        sps.withUnsafeBytes { spsRaw in
            pps.withUnsafeBytes { ppsRaw in
                guard
                    let spsBase = spsRaw.bindMemory(to: UInt8.self).baseAddress,
                    let ppsBase = ppsRaw.bindMemory(to: UInt8.self).baseAddress
                else {
                    return
                }
                let pointers: [UnsafePointer<UInt8>] = [spsBase, ppsBase]
                let sizes = [sps.count, pps.count]
                _ = CMVideoFormatDescriptionCreateFromH264ParameterSets(
                    allocator: kCFAllocatorDefault,
                    parameterSetCount: 2,
                    parameterSetPointers: pointers,
                    parameterSetSizes: sizes,
                    nalUnitHeaderLength: 4,
                    formatDescriptionOut: &format
                )
            }
        }
        return format
    }

    private static func nals(from data: Data) -> [Data] {
        let bytes = [UInt8](data)
        var result: [Data] = []
        var start: Int?
        var index = 0
        while index + 3 <= bytes.count {
            if bytes[index] == 0, bytes[index + 1] == 0, bytes[index + 2] == 1 {
                if let begin = start, begin < index {
                    result.append(Data(bytes[begin ..< index]))
                }
                index += 3
                start = index
            } else {
                index += 1
            }
        }
        if let begin = start, begin < bytes.count {
            result.append(Data(bytes[begin...]))
        }
        return result
    }
}
