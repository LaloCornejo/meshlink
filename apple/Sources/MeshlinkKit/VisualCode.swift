import Foundation

/// One 15 by 15 frame of the pairing cloud's dot ring.
public struct VisualCodeFrame: Equatable, Sendable {
    public static let side = 15
    public let bits: [Bool]
    public let index: Int

    public init(bits: [Bool], index: Int) {
        self.bits = bits
        self.index = index
    }

    /// Row-major bit at a cell, or false outside the grid.
    public func bit(row: Int, column: Int) -> Bool {
        guard (0 ..< Self.side).contains(row), (0 ..< Self.side).contains(column) else {
            return false
        }
        return bits[row * Self.side + column]
    }
}

/// Multi-frame visual pairing payload carried by the cloud.
///
/// Every frame is a 15 by 15 grid. Three corners are solid 3 by 3 registration
/// markers; the fourth corner carries the frame index and six dark cells. The
/// remaining 189 cells carry a 23-byte Reed-Solomon block (13 data bytes plus
/// 10 parity bytes, correcting up to five byte errors) followed by five zero
/// bits. The 13 data bytes are a frame index byte plus 12 link-stream bytes.
///
/// The link stream is `[length][UTF-8 link][CRC-32]` padded with zeros. Eight
/// frames therefore carry up to 96 stream bytes, or a 91-byte link.
public enum VisualCode {
    public static let side = 15
    public static let frameCount = 8
    public static let frameRate: Double = 12
    public static let maxLinkLength = 91
    private static let payloadCount = 12
    private static let codeBits = 184

    /// Encode a pairing link into eight frames, or nil when it is too long.
    public static func frames(for link: String) -> [VisualCodeFrame]? {
        let linkBytes = Array(link.utf8)
        guard !linkBytes.isEmpty, linkBytes.count <= maxLinkLength else { return nil }
        let crc = crc32(linkBytes)
        var stream: [UInt8] = [UInt8(linkBytes.count)]
        stream.append(contentsOf: linkBytes)
        stream.append(UInt8((crc >> 24) & 0xFF))
        stream.append(UInt8((crc >> 16) & 0xFF))
        stream.append(UInt8((crc >> 8) & 0xFF))
        stream.append(UInt8(crc & 0xFF))
        let capacity = payloadCount * frameCount
        if stream.count < capacity {
            stream.append(contentsOf: [UInt8](repeating: 0, count: capacity - stream.count))
        }
        return (0 ..< frameCount).map { index in
            let payload = Array(stream[index * payloadCount ..< (index + 1) * payloadCount])
            return VisualCodeFrame(bits: grid(index: index, payload: payload), index: index)
        }
    }

    static func grid(index: Int, payload: [UInt8]) -> [Bool] {
        let data: [UInt8] = [UInt8(index)] + payload
        let codeword = ReedSolomon.encode(data)
        var bits = [Bool](repeating: false, count: 225)

        var cursor = 0
        for row in 0 ..< side {
            for column in 0 ..< side {
                if isCorner(row: row, column: column) { continue }
                var bit = false
                if cursor < codeBits {
                    let byteIndex = cursor / 8
                    if byteIndex < codeword.count {
                        bit = (codeword[byteIndex] & (1 << (7 - (cursor % 8)))) != 0
                    }
                }
                bits[row * side + column] = bit
                cursor += 1
            }
        }

        // Solid registration markers in the top-left, top-right, bottom-left.
        for row in 0 ..< 3 {
            for column in 0 ..< 3 {
                bits[row * side + column] = true
                bits[row * side + (side - 3 + column)] = true
                bits[(side - 3 + row) * side + column] = true
            }
        }
        // Bottom-right corner: 3 index bits on the top row, six dark cells.
        for row in 0 ..< 3 {
            for column in 0 ..< 3 {
                bits[(side - 3 + row) * side + (side - 3 + column)] =
                    row == 0 && (index & (1 << column)) != 0
            }
        }
        return bits
    }

    private static func isCorner(row: Int, column: Int) -> Bool {
        let top = row < 3
        let bottom = row >= side - 3
        let left = column < 3
        let right = column >= side - 3
        return (top && left) || (top && right) || (bottom && left) || (bottom && right)
    }

    static func crc32(_ bytes: [UInt8]) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for byte in bytes {
            crc ^= UInt32(byte)
            for _ in 0 ..< 8 {
                crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB8_8320 : crc >> 1
            }
        }
        return ~crc
    }
}

/// Accumulates sampled cloud grids until one complete link is recovered.
public struct VisualCodeDecoder {
    private var payloads: [Int: [UInt8]] = [:]

    public init() {}

    public mutating func reset() {
        payloads.removeAll()
    }

    /// Submit one sampled 15 by 15 grid in any of the four orientations.
    /// Returns the pairing link once every needed frame is valid.
    public mutating func submit(bits: [Bool]) -> String? {
        guard bits.count == 225, let frame = Self.decodeFrame(bits) else { return nil }
        payloads[frame.index] = frame.payload
        guard let first = payloads[0] else { return nil }
        let length = Int(first[0])
        guard (1 ... VisualCode.maxLinkLength).contains(length) else {
            payloads.removeAll()
            return nil
        }
        let total = 1 + length + 4
        let needed = (total + 11) / 12
        guard needed <= VisualCode.frameCount else {
            payloads.removeAll()
            return nil
        }
        for index in 0 ..< needed where payloads[index] == nil {
            return nil
        }
        var stream: [UInt8] = []
        for index in 0 ..< needed {
            guard let payload = payloads[index] else { return nil }
            stream.append(contentsOf: payload)
        }
        let linkBytes = Array(stream[1 ..< (1 + length)])
        let offset = 1 + length
        let expectedCRC = (UInt32(stream[offset]) << 24)
            | (UInt32(stream[offset + 1]) << 16)
            | (UInt32(stream[offset + 2]) << 8)
            | UInt32(stream[offset + 3])
        guard VisualCode.crc32(linkBytes) == expectedCRC else {
            payloads.removeAll()
            return nil
        }
        guard
            let link = String(bytes: linkBytes, encoding: .utf8),
            link.hasPrefix("meshlink://pair")
        else {
            payloads.removeAll()
            return nil
        }
        payloads.removeAll()
        return link
    }

    /// Quick check that one sampled orientation carries a valid frame.
    public static func accepts(_ bits: [Bool]) -> Bool {
        bits.count == 225 && decodeFrame(bits) != nil
    }

    static func decodeFrame(_ input: [Bool]) -> (index: Int, payload: [UInt8])? {
        var grid = input
        for _ in 0 ..< 4 {
            if let frame = decodeOriented(grid) {
                return frame
            }
            if let frame = decodeOriented(mirrorHorizontally(grid)) {
                return frame
            }
            grid = rotateClockwise(grid)
        }
        return nil
    }

    private static func decodeOriented(_ bits: [Bool]) -> (index: Int, payload: [UInt8])? {
        func value(_ row: Int, _ column: Int) -> Bool {
            bits[row * VisualCode.side + column]
        }
        for row in 0 ..< 3 {
            for column in 0 ..< 3 {
                guard
                    value(row, column),
                    value(row, VisualCode.side - 3 + column),
                    value(VisualCode.side - 3 + row, column)
                else {
                    return nil
                }
            }
        }
        for row in (VisualCode.side - 2) ..< VisualCode.side {
            for column in (VisualCode.side - 3) ..< VisualCode.side where value(row, column) {
                return nil
            }
        }

        var cursor = 0
        var stream = [UInt8](repeating: 0, count: 23)
        for row in 0 ..< VisualCode.side {
            for column in 0 ..< VisualCode.side {
                let top = row < 3
                let bottom = row >= VisualCode.side - 3
                let left = column < 3
                let right = column >= VisualCode.side - 3
                if (top && left) || (top && right) || (bottom && left) || (bottom && right) {
                    continue
                }
                if cursor < 184, value(row, column) {
                    stream[cursor / 8] |= 1 << (7 - (cursor % 8))
                }
                cursor += 1
            }
        }
        guard let data = ReedSolomon.decode(stream), data.count == 13 else { return nil }
        let index = Int(data[0])
        guard index < VisualCode.frameCount else { return nil }
        return (index, Array(data[1 ..< 13]))
    }

    private static func mirrorHorizontally(_ bits: [Bool]) -> [Bool] {
        var out = [Bool](repeating: false, count: 225)
        for row in 0 ..< VisualCode.side {
            for column in 0 ..< VisualCode.side {
                out[row * VisualCode.side + column] =
                    bits[row * VisualCode.side + (VisualCode.side - 1 - column)]
            }
        }
        return out
    }

    private static func rotateClockwise(_ bits: [Bool]) -> [Bool] {
        var out = [Bool](repeating: false, count: 225)
        for row in 0 ..< VisualCode.side {
            for column in 0 ..< VisualCode.side {
                out[column * VisualCode.side + (VisualCode.side - 1 - row)] =
                    bits[row * VisualCode.side + column]
            }
        }
        return out
    }
}
