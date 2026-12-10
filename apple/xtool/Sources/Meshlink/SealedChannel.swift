import Foundation
import MeshlinkKit

/// Authenticated controller channel. Seals every frame after auth_ok.
actor SealedChannel {
    private let channel: ControlChannel
    private var sealer: Sealer
    private var opener: Opener

    init(channel: ControlChannel, keys: SessionKeys) {
        self.channel = channel
        self.sealer = Sealer(
            key: keys.controlClientToServer,
            aad: Data("meshlink/control/c2s".utf8)
        )
        self.opener = Opener(
            key: keys.controlServerToClient,
            aad: Data("meshlink/control/s2c".utf8)
        )
    }

    func send(_ text: String) async throws {
        let sealed = try sealer.seal(Data(text.utf8))
        try await channel.send(binary: sealed)
    }

    func receive() async throws -> String {
        while true {
            let data = try await channel.receiveBinary()
            let plaintext = try opener.open(data)
            if let envelope = try? JSONDecoder().decode(Envelope.self, from: plaintext),
               envelope.t == "pong" {
                continue
            }
            return String(decoding: plaintext, as: UTF8.self)
        }
    }
}
