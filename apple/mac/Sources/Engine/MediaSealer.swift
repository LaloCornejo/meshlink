import CryptoKit
import Foundation

/// Seals MJPEG fragments for the controller's media channel.
final class MediaSealer {
    private let key: SymmetricKey

    init(key: Data) {
        self.key = SymmetricKey(data: key)
    }

    func seal(
        sequence: UInt32,
        timestampMS: UInt32,
        flags: UInt8,
        kind: UInt8 = 0,
        payload: Data
    ) -> Data? {
        guard payload.count <= 1_200 else { return nil }
        var header = [UInt8](repeating: 0, count: 16)
        header[0] = 0x44
        header[1] = 0x4D
        header[2] = 1
        header[3] = kind
        header[4] = 1
        header[5] = flags
        write(sequence, into: &header, at: 6)
        write(timestampMS, into: &header, at: 10)
        header[14] = UInt8(payload.count & 0xFF)
        header[15] = UInt8((payload.count >> 8) & 0xFF)

        var nonceBytes = [UInt8](repeating: 0, count: 12)
        let value = UInt64(sequence).littleEndian
        withUnsafeBytes(of: value) { raw in
            for index in 0 ..< 8 {
                nonceBytes[4 + index] = raw[index]
            }
        }
        guard let nonce = try? ChaChaPoly.Nonce(data: Data(nonceBytes)) else {
            return nil
        }
        guard let box = try? ChaChaPoly.seal(
            payload,
            using: key,
            nonce: nonce,
            authenticating: Data(header)
        ) else {
            return nil
        }
        var datagram = Data(header)
        datagram.append(box.ciphertext)
        datagram.append(box.tag)
        return datagram
    }

    private func write(_ value: UInt32, into bytes: inout [UInt8], at offset: Int) {
        bytes[offset] = UInt8(value & 0xFF)
        bytes[offset + 1] = UInt8((value >> 8) & 0xFF)
        bytes[offset + 2] = UInt8((value >> 16) & 0xFF)
        bytes[offset + 3] = UInt8((value >> 24) & 0xFF)
    }
}
