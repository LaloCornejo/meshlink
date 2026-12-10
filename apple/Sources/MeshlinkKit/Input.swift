import CryptoKit
import Foundation

/// One pointer sample. Mirrors `InputPacket` in `meshlink-proto`.
public struct InputPacket: Equatable, Sendable {
    public var kind: UInt8
    public var sequence: UInt32
    public var timestampMS: UInt32
    public var display: UInt8
    public var flags: UInt8
    public var x: UInt16
    public var y: UInt16
    public var aux: Int16

    public init(
        kind: UInt8 = 0,
        sequence: UInt32,
        timestampMS: UInt32,
        display: UInt8 = 0,
        flags: UInt8 = 0,
        x: UInt16,
        y: UInt16,
        aux: Int16 = 0
    ) {
        self.kind = kind
        self.sequence = sequence
        self.timestampMS = timestampMS
        self.display = display
        self.flags = flags
        self.x = x
        self.y = y
        self.aux = aux
    }

    /// 20-byte little-endian header.
    public func encoded() -> Data {
        var data = Data(capacity: 20)
        data.append(contentsOf: [0x4C, 0x4D])
        data.append(1)
        data.append(kind)
        appendLE(sequence, to: &data)
        appendLE(timestampMS, to: &data)
        data.append(display)
        data.append(flags)
        appendLE(x, to: &data)
        appendLE(y, to: &data)
        appendLE(UInt16(bitPattern: aux), to: &data)
        return data
    }
}

/// Seals pointer samples as `header[20] | tag[16]`.
public struct InputDatagramSealer {
    private let key: SymmetricKey

    public init(key: Data) {
        self.key = SymmetricKey(data: key)
    }

    public func seal(_ packet: InputPacket) throws -> Data {
        let header = packet.encoded()
        let nonce = try ChaChaPoly.Nonce(data: nonceBytes(packet.sequence))
        let box = try ChaChaPoly.seal(Data(), using: key, nonce: nonce, authenticating: header)
        var out = header
        out.append(box.ciphertext)
        out.append(box.tag)
        return out
    }

    private func nonceBytes(_ sequence: UInt32) -> Data {
        var bytes = [UInt8](repeating: 0, count: 12)
        withUnsafeBytes(of: UInt64(sequence).littleEndian) { raw in
            for index in 0 ..< 8 {
                bytes[4 + index] = raw[index]
            }
        }
        return Data(bytes)
    }
}

private func appendLE<T: FixedWidthInteger>(_ value: T, to data: inout Data) {
    var little = value.littleEndian
    withUnsafeBytes(of: &little) { data.append(contentsOf: $0) }
}
