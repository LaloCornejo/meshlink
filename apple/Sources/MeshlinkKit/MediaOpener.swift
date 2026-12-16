import CryptoKit
import Foundation

/// Header for one sealed media fragment.
public struct MediaHeader: Sendable {
    public let kind: UInt8
    public let flags: UInt8
    public let sequence: UInt32
    public let timestampMS: UInt32
    public let length: UInt16
}

/// Opens sealed MJPEG fragments from the target and rejects replays.
public final class MediaOpener {
    private let key: SymmetricKey
    private var maxSequence: UInt32 = 0
    private var window: UInt64 = 0

    public init(key: Data) {
        self.key = SymmetricKey(data: key)
    }

    public func open(_ datagram: Data) throws -> (MediaHeader, Data) {
        let bytes = [UInt8](datagram)
        guard bytes.count >= 32 else { throw MediaError.short }
        guard bytes[0] == 0x44, bytes[1] == 0x4D, bytes[2] == 1, bytes[4] == 1 else {
            throw MediaError.header
        }
        let sequence = u32(bytes, 6)
        let timestamp = u32(bytes, 10)
        let length = Int(bytes[14]) | Int(bytes[15]) << 8
        guard bytes.count == 16 + length + 16 else { throw MediaError.length }
        let next = try advance(sequence)

        let nonce = try ChaChaPoly.Nonce(data: streamNonce(sequence))
        let box = try ChaChaPoly.SealedBox(
            nonce: nonce,
            ciphertext: Data(bytes[16 ..< 16 + length]),
            tag: Data(bytes[16 + length ..< bytes.count])
        )
        let payload = try ChaChaPoly.open(
            box,
            using: key,
            authenticating: Data(bytes[0 ..< 16])
        )
        maxSequence = next.0
        window = next.1
        return (
            MediaHeader(
                kind: bytes[3],
                flags: bytes[5],
                sequence: sequence,
                timestampMS: timestamp,
                length: UInt16(length)
            ),
            payload
        )
    }

    private func advance(_ sequence: UInt32) throws -> (UInt32, UInt64) {
        guard sequence != 0 else { throw MediaError.replay }
        if sequence > maxSequence {
            let shift = sequence - maxSequence
            let shifted = shift >= 64 ? 0 : window << shift
            return (sequence, shifted | 1)
        }
        let delta = maxSequence - sequence
        guard delta < 64 else { throw MediaError.replay }
        guard window & (1 << UInt64(delta)) == 0 else { throw MediaError.replay }
        return (maxSequence, window | (1 << UInt64(delta)))
    }

    private func u32(_ bytes: [UInt8], _ offset: Int) -> UInt32 {
        UInt32(bytes[offset])
            | UInt32(bytes[offset + 1]) << 8
            | UInt32(bytes[offset + 2]) << 16
            | UInt32(bytes[offset + 3]) << 24
    }
}

public enum MediaError: Error {
    case short
    case header
    case length
    case replay
}

/// 12-byte ChaCha20 nonce for a stream counter: four zero bytes then little-endian counter.
public func streamNonce(_ sequence: UInt32) -> Data {
    var bytes = [UInt8](repeating: 0, count: 12)
    let value = UInt64(sequence).littleEndian
    withUnsafeBytes(of: value) { raw in
        for index in 0 ..< 8 {
            bytes[4 + index] = raw[index]
        }
    }
    return Data(bytes)
}
