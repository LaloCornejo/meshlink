import Foundation
import MeshlinkKit
import Network

/// Sends sealed pointer samples over UDP.
@MainActor
final class UDPInputSender {
    private let connection: NWConnection
    private let sealer: InputDatagramSealer
    private let queue = DispatchQueue(label: "com.meshlink.udp")
    private var sequence: UInt32 = 0

    init(host: String, key: Data) {
        self.sealer = InputDatagramSealer(key: key)
        self.connection = NWConnection(
            host: NWEndpoint.Host(host),
            port: NWEndpoint.Port(rawValue: MeshlinkProtocol.dataPort)!,
            using: .udp
        )
    }

    func start() {
        connection.start(queue: queue)
    }

    func stop() {
        connection.cancel()
    }

    func sendMove(display: UInt8, x: UInt16, y: UInt16) {
        sequence &+= 1
        let packet = InputPacket(
            sequence: sequence,
            timestampMS: UInt32(truncatingIfNeeded: UInt64(Date().timeIntervalSince1970 * 1000)),
            display: display,
            x: x,
            y: y
        )
        guard let blob = try? sealer.seal(packet) else { return }
        connection.send(content: blob, completion: .contentProcessed { _ in })
    }
}
