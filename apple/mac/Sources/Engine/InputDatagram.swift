import CryptoKit
import Darwin
import Foundation
import MeshlinkKit

struct InputPacket {
    let kind: UInt8
    let sequence: UInt32
    let timestampMS: UInt32
    let display: UInt8
    let x: UInt16
    let y: UInt16

    init?(header: Data) {
        guard header.count == 20 else { return nil }
        let bytes = [UInt8](header)
        guard bytes[0] == 0x4C, bytes[1] == 0x4D else { return nil }
        guard bytes[2] == 1 else { return nil }
        kind = bytes[3]
        sequence = UInt32(bytes[4])
            | UInt32(bytes[5]) << 8
            | UInt32(bytes[6]) << 16
            | UInt32(bytes[7]) << 24
        timestampMS = UInt32(bytes[8])
            | UInt32(bytes[9]) << 8
            | UInt32(bytes[10]) << 16
            | UInt32(bytes[11]) << 24
        display = bytes[12]
        x = UInt16(bytes[14]) | UInt16(bytes[15]) << 8
        y = UInt16(bytes[16]) | UInt16(bytes[17]) << 8
    }
}

/// Opens sealed UDP pointer samples and rejects replays.
struct InputDatagramOpener {
    private let key: SymmetricKey
    private var maxSequence: UInt32 = 0
    private var window: UInt64 = 0

    init(key: Data) {
        self.key = SymmetricKey(data: key)
    }

    mutating func open(_ datagram: Data) throws -> InputPacket {
        guard datagram.count == 36 else { throw MLCryptoError.shortPacket }
        let header = datagram.prefix(20)
        guard let packet = InputPacket(header: header) else {
            throw MLCryptoError.aead
        }
        let next = try advance(packet.sequence)

        let nonceData = Self.nonce(packet.sequence)
        let nonce = try ChaChaPoly.Nonce(data: nonceData)
        let body = datagram.dropFirst(20)
        let ciphertext = body.dropLast(16)
        let tag = body.suffix(16)
        let box = try ChaChaPoly.SealedBox(nonce: nonce, ciphertext: ciphertext, tag: tag)

        do {
            _ = try ChaChaPoly.open(box, using: key, authenticating: header)
        } catch {
            throw MLCryptoError.aead
        }

        maxSequence = next.0
        window = next.1
        return packet
    }

    private func advance(_ sequence: UInt32) throws -> (UInt32, UInt64) {
        guard sequence != 0 else { throw MLCryptoError.replay }
        if sequence > maxSequence {
            let shift = sequence - maxSequence
            let shifted = shift >= 64 ? 0 : window << shift
            return (sequence, shifted | 1)
        }
        let delta = maxSequence - sequence
        guard delta < 64 else { throw MLCryptoError.tooOld }
        guard window & (1 << UInt64(delta)) == 0 else { throw MLCryptoError.replay }
        return (maxSequence, window | (1 << UInt64(delta)))
    }

    private static func nonce(_ sequence: UInt32) -> Data {
        var bytes = [UInt8](repeating: 0, count: 12)
        let value = UInt64(sequence).littleEndian
        withUnsafeBytes(of: value) { raw in
            for index in 0 ..< 8 {
                bytes[4 + index] = raw[index]
            }
        }
        return Data(bytes)
    }
}

/// The authenticated pointer channel. One controller owns it at a time.
final class InputChannel: @unchecked Sendable {
    private let lock = NSLock()
    private var opener: InputDatagramOpener?
    private var owner: String?

    func activate(peer: String, key: Data) {
        lock.lock()
        opener = InputDatagramOpener(key: key)
        owner = peer
        lock.unlock()
    }

    func deactivate(peer: String) {
        lock.lock()
        if owner == peer {
            opener = nil
            owner = nil
        }
        lock.unlock()
    }

    func clear() {
        lock.lock()
        opener = nil
        owner = nil
        lock.unlock()
    }

    func open(_ datagram: Data) -> InputPacket? {
        lock.lock()
        defer { lock.unlock() }
        guard var opener else { return nil }
        guard let packet = try? opener.open(datagram) else { return nil }
        self.opener = opener
        return packet
    }
}

enum UDPServerError: LocalizedError {
    case bind(Int32)

    var errorDescription: String? {
        switch self {
        case .bind(let code):
            return "UDP bind failed: \(String(cString: strerror(code)))"
        }
    }
}

/// Reads sealed pointer datagrams on port 47801.
final class UDPServer: @unchecked Sendable {
    private let queue = DispatchQueue(label: "meshlink.udp.listener")
    private let lock = NSLock()
    private var descriptor: Int32 = -1
    private var source: DispatchSourceRead?
    private var lastSource: sockaddr_in?

    var onDatagram: ((Data, sockaddr_in) -> Void)?
    var onError: ((String) -> Void)?

    func start(port: UInt16) throws {
        let fd = socket(AF_INET, SOCK_DGRAM, 0)
        guard fd >= 0 else { throw UDPServerError.bind(errno) }

        var reuse: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, socklen_t(MemoryLayout<Int32>.size))

        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = 0

        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bound == 0 else {
            let code = errno
            close(fd)
            throw UDPServerError.bind(code)
        }

        let flags = fcntl(fd, F_GETFL, 0)
        _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)

        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler { [weak self] in
            self?.drain()
        }
        source.setCancelHandler {
            close(fd)
        }
        source.resume()

        lock.lock()
        descriptor = fd
        self.source = source
        lock.unlock()
    }

    func stop() {
        lock.lock()
        let source = self.source
        self.source = nil
        descriptor = -1
        lock.unlock()
        source?.cancel()
    }

    func remember(_ source: sockaddr_in) {
        lock.lock()
        lastSource = source
        lock.unlock()
    }

    /// Send a media datagram to the last authenticated input source.
    func sendMedia(_ data: Data) {
        lock.lock()
        let fd = descriptor
        let source = lastSource
        lock.unlock()
        guard fd >= 0, var source else { return }
        data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            withUnsafePointer(to: &source) { pointer in
                pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    _ = sendto(
                        fd,
                        base,
                        data.count,
                        0,
                        $0,
                        socklen_t(MemoryLayout<sockaddr_in>.size)
                    )
                }
            }
        }
    }

    private func drain() {
        var buffer = [UInt8](repeating: 0, count: 2_048)
        while true {
            var source = sockaddr_in()
            var length = socklen_t(MemoryLayout<sockaddr_in>.size)
            let count = withUnsafeMutablePointer(to: &source) { pointer in
                pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    recvfrom(descriptor, &buffer, buffer.count, 0, $0, &length)
                }
            }
            if count <= 0 {
                if count < 0, errno != EAGAIN, errno != EWOULDBLOCK {
                    onError?(String(cString: strerror(errno)))
                }
                return
            }
            onDatagram?(Data(buffer[0 ..< count]), source)
        }
    }
}
