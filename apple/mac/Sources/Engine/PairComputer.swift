import Foundation
import MeshlinkKit
import os

private let pairComputerLog = Logger(
    subsystem: "com.lalocornejo.meshlink.mac",
    category: "pair-computer"
)

enum PairComputerError: LocalizedError {
    case badLink
    case badIdentity
    case fingerprint
    case nonce
    case sas
    case remote(String)

    var errorDescription: String? {
        switch self {
        case .badLink: "This is not a valid pairing link."
        case .badIdentity: "The PC sent an invalid identity."
        case .fingerprint: "The PC key does not match the link."
        case .nonce: "The pairing link expired or was replayed."
        case .sas: "The codes did not match. Pairing stopped."
        case .remote(let message): message
        }
    }
}

/// Pairs this Mac as a controller of another computer, using the other
/// machine's `meshlink://pair` link.
@MainActor
final class PairComputerSession: ObservableObject {
    enum Phase: Equatable {
        case idle
        case connecting
        case confirming(sas: String)
        case paired(name: String)
        case failed(String)
    }

    @Published private(set) var phase: Phase = .idle
    @Published var link = ""

    var onPaired: (() -> Void)?

    private let identity: Identity
    private let localName: String
    private var channel: ControlChannel?
    private var pending: TargetRecord?
    private var task: Task<Void, Never>?

    init(identity: Identity, localName: String) {
        self.identity = identity
        self.localName = localName
    }

    func pair() {
        guard phase != .connecting else { return }
        let raw = link.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let parsed = try parse(raw)
            phase = .connecting
            let channel = ControlChannel()
            self.channel = channel
            task = Task {
                await run(
                    channel: channel,
                    url: parsed.url,
                    code: parsed.code,
                    host: parsed.host,
                    targetPort: parsed.targetPort
                )
            }
        } catch {
            phase = .failed(error.localizedDescription)
        }
    }

    func confirm() {
        guard case .confirming(let sas) = phase, let channel, let pending else { return }
        task = Task {
            do {
                try await channel.send(text: try Wire.encode(PairCommit(sas: sas)))
                let text = try await channel.receive()
                let reply = try Wire.decode(PairCommit.self, from: Data(text.utf8))
                guard reply.sas == sas else { throw PairComputerError.sas }
                TargetStore.upsert(pending)
                onPaired?()
                phase = .paired(name: pending.name)
                await channel.close()
            } catch {
                phase = .failed(error.localizedDescription)
                await channel.close()
            }
        }
    }

    func cancel() {
        task?.cancel()
        task = nil
        if let channel {
            Task { await channel.close() }
        }
        channel = nil
        pending = nil
        phase = .idle
    }

    func reset() {
        cancel()
        link = ""
    }

    var sasDisplay: String {
        guard case .confirming(let sas) = phase, sas.count == 6 else {
            if case .confirming(let sas) = phase { return sas }
            return ""
        }
        let middle = sas.index(sas.startIndex, offsetBy: 3)
        return "\(sas[..<middle]) \(sas[middle...])"
    }

    private func run(
        channel: ControlChannel,
        url: URL,
        code: PairingCode,
        host: String,
        targetPort: UInt16
    ) async {
        do {
            await channel.connect(to: url)
            let publicIdentity = identity.publicIdentity
            let deviceID = publicIdentity.fingerprint.hex

            try await channel.send(
                text: try Wire.encode(
                    OutClientHello(
                        proto: 1,
                        deviceID: deviceID,
                        name: localName,
                        capabilities: 0b11,
                        identity: publicIdentity.bytes.base64EncodedString()
                    )
                )
            )

            let helloText = try await channel.receive()
            guard Wire.tag(in: Data(helloText.utf8)) == "hello_ok" else {
                throw PairComputerError.remote("Expected hello_ok.")
            }
            let hello = try Wire.decode(ClientHelloOk.self, from: Data(helloText.utf8))
            guard hello.proto == 1 else {
                throw PairComputerError.remote("Unsupported protocol.")
            }
            guard hello.deviceID == code.fingerprint.hex else {
                throw PairComputerError.badIdentity
            }
            guard
                let identityText = hello.identity,
                let targetData = Data(base64Encoded: identityText),
                let target = PublicIdentity(bytes: targetData),
                target.fingerprint == code.fingerprint
            else {
                throw PairComputerError.fingerprint
            }

            let beginText = try await channel.receive()
            guard Wire.tag(in: Data(beginText.utf8)) == "pair_begin" else {
                throw PairComputerError.remote("Expected pair_begin.")
            }
            let begin = try Wire.decode(InPairBegin.self, from: Data(beginText.utf8))
            guard begin.deviceID == code.fingerprint.hex else {
                throw PairComputerError.badIdentity
            }
            guard
                let beginIdentity = Data(base64Encoded: begin.identity),
                let beginTarget = PublicIdentity(bytes: beginIdentity),
                beginTarget == target
            else {
                throw PairComputerError.badIdentity
            }
            guard Data(base64Encoded: begin.nonce) == code.nonce else {
                throw PairComputerError.nonce
            }
            guard
                let targetEphemeral = Data(base64Encoded: begin.ephemeral),
                targetEphemeral.count == 32
            else {
                throw PairComputerError.badIdentity
            }

            let ephemeral = EphemeralKey()
            let transcript = pairTranscript(
                controllerID: deviceID,
                targetID: begin.deviceID,
                nonce: code.nonce,
                controllerSigning: publicIdentity.signing,
                targetSigning: target.signing,
                controllerEphemeral: ephemeral.publicKey,
                targetEphemeral: targetEphemeral
            )
            let signature = try identity.sign(transcript)

            try await channel.send(
                text: try Wire.encode(
                    OutPairProof(
                        identity: publicIdentity.bytes.base64EncodedString(),
                        ephemeral: ephemeral.publicKey.base64EncodedString(),
                        signature: signature.base64EncodedString()
                    )
                )
            )

            let shared = try ephemeral.agree(with: targetEphemeral)
            let keys = deriveSession(shared: shared, transcript: transcript)
            pending = TargetRecord(
                deviceID: begin.deviceID,
                name: hello.name,
                signing: target.signing,
                agreement: target.agreement,
                url: "ws://\(host):\(targetPort)"
            )
            pairComputerLog.info("pairing \(hello.name, privacy: .public); waiting for SAS")
            phase = .confirming(sas: keys.sas)
        } catch {
            pairComputerLog.error("pairing failed: \(error.localizedDescription, privacy: .public)")
            phase = .failed(error.localizedDescription)
            await channel.close()
        }
    }

    private func parse(
        _ raw: String
    ) throws -> (url: URL, code: PairingCode, host: String, targetPort: UInt16) {
        guard
            let components = URLComponents(string: raw),
            components.scheme == "meshlink"
        else {
            throw PairComputerError.badLink
        }
        let items = components.queryItems ?? []
        let map = Dictionary(items.map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { first, _ in first })
        guard
            let host = map["h"], !host.isEmpty,
            let portText = map["p"], let pairPort = UInt16(portText),
            let encoded = map["d"],
            let codeData = Data(base64URL: encoded),
            let code = PairingCode(bytes: codeData),
            let url = URL(string: "ws://\(host):\(pairPort)")
        else {
            throw PairComputerError.badLink
        }
        let targetPort = map["tp"].flatMap(UInt16.init) ?? pairPort
        return (url, code, host, targetPort)
    }
}
