import Foundation
import MeshlinkKit
import UIKit

/// Reconnect to a paired target and prove the sealed session.
@MainActor
final class SessionController: ObservableObject {
    enum State: Equatable {
        case idle
        case connecting
        case authenticated(milliseconds: Double)
        case failed(String)
    }

    @Published private(set) var state: State = .idle
    @Published private(set) var remote: RemoteSession?

    private var channel: ControlChannel?

    func connect(identity: Identity, peer: PeerRecord) {
        if case .connecting = state { return }
        state = .connecting
        Task { await run(identity: identity, peer: peer) }
    }

    func disconnect() {
        Task { await channel?.close() }
        channel = nil
        remote = nil
        state = .idle
    }

    private func run(identity: Identity, peer: PeerRecord) async {
        do {
            guard let url = URL(string: "ws://\(peer.host):\(peer.port)") else {
                throw PairingError.badLink
            }
            let channel = ControlChannel()
            self.channel = channel
            await channel.connect(to: url)

            let publicIdentity = identity.publicIdentity
            let deviceID = publicIdentity.fingerprint.hexString
            try await channel.send(
                text: try WireCodec.encode(
                    Hello(
                        proto: 1,
                        deviceID: deviceID,
                        name: UIDevice.current.name,
                        capabilities: 0b11,
                        identity: publicIdentity.bytes.base64EncodedString()
                    )
                )
            )

            let hello: HelloOk = try await next(channel)
            guard hello.deviceID == peer.deviceID else { throw PairingError.badIdentity }
            guard let target = PublicIdentity(
                bytes: Data(base64Encoded: hello.identity ?? "") ?? Data()
            ) else {
                throw PairingError.badIdentity
            }
            guard target.signing == peer.signing else { throw PairingError.fingerprint }

            let challenge: AuthChallenge = try await next(channel)
            guard
                let nonce = Data(base64Encoded: challenge.nonce),
                let targetEphemeral = Data(base64Encoded: challenge.ephemeral),
                targetEphemeral.count == 32
            else {
                throw PairingError.badIdentity
            }

            let ephemeral = EphemeralKey()
            let transcript = authTranscript(
                controllerID: deviceID,
                targetID: peer.deviceID,
                challenge: nonce,
                controllerEphemeral: ephemeral.publicKey,
                targetEphemeral: targetEphemeral
            )
            let signature = try identity.sign(transcript)
            try await channel.send(
                text: try WireCodec.encode(
                    AuthResponse(
                        deviceID: deviceID,
                        signature: signature.base64EncodedString(),
                        ephemeral: ephemeral.publicKey.base64EncodedString()
                    )
                )
            )

            let authOk: AuthOk = try await next(channel)
            guard authOk.deviceID == peer.deviceID else { throw PairingError.badIdentity }

            let shared = try ephemeral.agree(with: targetEphemeral)
            let keys = deriveSession(shared: shared, transcript: transcript)
            let sealed = SealedChannel(channel: channel, keys: keys)

            let stamp = UInt64(Date().timeIntervalSince1970 * 1000)
            let started = Date()
            try await sealed.send(try WireCodec.encode(PingOut(tsMS: stamp)))
            let reply: PongIn = try WireCodec.decode(PongIn.self, from: try await sealed.receive())
            guard reply.tsMS == stamp else { throw PairingError.sas }
            remote = RemoteSession(
                peer: peer,
                control: sealed,
                inputKey: keys.inputClientToServer
            )
            state = .authenticated(milliseconds: Date().timeIntervalSince(started) * 1000)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    private func next<T: Decodable>(_ channel: ControlChannel) async throws -> T {
        try WireCodec.decode(T.self, from: try await channel.receive())
    }
}


/// Everything the remote control screen needs after authentication.
struct RemoteSession {
    let peer: PeerRecord
    let control: SealedChannel
    let inputKey: Data
}
