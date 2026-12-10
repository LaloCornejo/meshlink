import Foundation
import MeshlinkKit
import UIKit

/// Drives the first-pair handshake. One instance per pairing attempt.
@MainActor
final class PairingController: ObservableObject {
    enum Phase: Equatable {
        case scanning
        case connecting
        case confirming(sas: String)
        case paired(peer: PeerRecord)
        case failed(String)
    }

    @Published private(set) var phase: Phase = .scanning
    @Published private(set) var targetName: String = ""

    private let identity: Identity
    private let deviceID: String
    private var channel: ControlChannel?
    private var pendingPeer: PeerRecord?

    init(identity: Identity) {
        self.identity = identity
        self.deviceID = identity.publicIdentity.fingerprint.hexString
    }

    /// Entry point from the scanner or the paste field.
    func begin(_ raw: String) {
        guard let payload = QRPayload.parse(raw) else {
            phase = .failed(PairingError.badLink.localizedDescription)
            return
        }
        phase = .connecting
        Task { await pair(payload) }
    }

    func retry() {
        Task { await channel?.close() }
        channel = nil
        pendingPeer = nil
        targetName = ""
        phase = .scanning
    }

    func cancel() {
        Task { await channel?.close() }
        channel = nil
        phase = .scanning
    }

    private func pair(_ payload: QRPayload) async {
        do {
            guard let url = payload.webSocketURL else { throw PairingError.badLink }
            let channel = ControlChannel()
            self.channel = channel
            await channel.connect(to: url)

            let publicIdentity = identity.publicIdentity
            let hello = Hello(
                proto: 1,
                deviceID: deviceID,
                name: UIDevice.current.name,
                capabilities: 0b11,
                identity: publicIdentity.bytes.base64EncodedString()
            )
            try await channel.send(text: try WireCodec.encode(hello))

            let helloOk: HelloOk = try await next(channel)
            targetName = helloOk.name

            let begin: PairBegin = try await next(channel)
            guard let target = PublicIdentity(bytes: Data(base64Encoded: begin.identity) ?? Data()) else {
                throw PairingError.badIdentity
            }
            guard target.fingerprint == payload.code.fingerprint else {
                throw PairingError.fingerprint
            }
            guard begin.deviceID == target.fingerprint.hexString else {
                throw PairingError.badIdentity
            }
            guard Data(base64Encoded: begin.nonce) == payload.code.nonce else {
                throw PairingError.nonce
            }
            guard
                let targetEphemeral = Data(base64Encoded: begin.ephemeral),
                targetEphemeral.count == 32
            else {
                throw PairingError.badIdentity
            }

            let ephemeral = EphemeralKey()
            let transcript = pairTranscript(
                controllerID: deviceID,
                targetID: begin.deviceID,
                nonce: payload.code.nonce,
                controllerSigning: publicIdentity.signing,
                targetSigning: target.signing,
                controllerEphemeral: ephemeral.publicKey,
                targetEphemeral: targetEphemeral
            )
            let signature = try identity.sign(transcript)

            try await channel.send(
                text: try WireCodec.encode(
                    PairProof(
                        identity: publicIdentity.bytes.base64EncodedString(),
                        ephemeral: ephemeral.publicKey.base64EncodedString(),
                        signature: signature.base64EncodedString()
                    )
                )
            )

            let shared = try ephemeral.agree(with: targetEphemeral)
            let session = deriveSession(shared: shared, transcript: transcript)
            pendingPeer = PeerRecord(
                deviceID: begin.deviceID,
                name: helloOk.name,
                signing: target.signing,
                agreement: target.agreement,
                host: payload.host,
                port: payload.targetPort,
                pairedAt: Date()
            )
            phase = .confirming(sas: session.sas)
        } catch {
            phase = .failed(error.localizedDescription)
        }
    }

    /// Called when the user confirms that both six-digit codes match.
    func confirm() {
        guard case .confirming(let sas) = phase, let channel, let peer = pendingPeer else {
            phase = .failed(PairingError.notReady.localizedDescription)
            return
        }
        Task {
            do {
                try await channel.send(text: try WireCodec.encode(PairCommit(sas: sas)))
                let reply: PairCommitReply = try await next(channel)
                guard reply.sas == sas else { throw PairingError.sas }
                await channel.close()
                PeerStore.add(peer)
                phase = .paired(peer: peer)
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }

    private func next<T: Decodable>(_ channel: ControlChannel) async throws -> T {
        let text = try await channel.receive()
        return try WireCodec.decode(T.self, from: text)
    }
}
