import AppKit
import CoreImage
import Foundation
import MeshlinkKit
import os

private let pairLog = Logger(subsystem: "com.lalocornejo.meshlink.mac", category: "pairing")

struct PairingAddress: Identifiable, Equatable {
    let id: String
    let label: String
    let host: String

    static func candidates() -> [PairingAddress] {
        LocalAddresses.v4()
            .compactMap { host -> PairingAddress? in
                let parts = host.split(separator: ".").compactMap { Int($0) }
                guard parts.count == 4 else { return nil }
                if parts[0] == 100, (64 ... 127).contains(parts[1]) {
                    return PairingAddress(id: host, label: "Tailscale", host: host)
                }
                if parts[0] == 10 || (parts[0] == 192 && parts[1] == 168)
                    || (parts[0] == 172 && (16 ... 31).contains(parts[1]))
                {
                    return PairingAddress(id: host, label: "LAN", host: host)
                }
                return nil
            }
            .sorted { left, right in
                if left.label != right.label { return left.label == "Tailscale" }
                return left.host < right.host
            }
    }
}

@MainActor
final class PairingSession: ObservableObject {
    enum Phase: Equatable {
        case waiting
        case confirming(sas: String)
        case paired(name: String)
        case failed(String)
    }

    @Published private(set) var phase: Phase = .waiting
    @Published private(set) var link = ""
    @Published private(set) var qrMatrix: [[Bool]]?
    @Published private(set) var sas: String?
    @Published private(set) var addresses: [PairingAddress] = []
    @Published private(set) var selected: PairingAddress?
    @Published private(set) var busy = false

    private let identity: Identity
    private let targetPort: UInt16
    private let pairPort: UInt16
    private var nonce = Data()
    private var server: WebSocketServer?
    private var connection: WebSocketConnection?
    private var started = false

    var onPaired: (() -> Void)?

    init(identity: Identity, targetPort: UInt16 = 47_800, pairPort: UInt16 = 47_802) {
        self.identity = identity
        self.targetPort = targetPort
        self.pairPort = pairPort
    }

    func start() {
        guard !started else { return }
        started = true
        nonce = Data((0 ..< 6).map { _ in UInt8.random(in: 0 ... 255) })
        addresses = PairingAddress.candidates()
        selected = addresses.first
        buildLink()

        let server = WebSocketServer()
        server.onConnection = { [weak self] connection in
            Task { @MainActor in self?.accept(connection) }
        }
        server.onState = { [weak self] state in
            Task { @MainActor in
                if case .failed(let error) = state {
                    self?.phase = .failed(error.localizedDescription)
                }
            }
        }

        do {
            try server.start(port: pairPort)
            self.server = server
        } catch {
            phase = .failed(error.localizedDescription)
        }
    }

    func stop() {
        connection?.close()
        connection = nil
        server?.stop()
        server = nil
        started = false
    }

    func select(_ address: PairingAddress) {
        guard phase == .waiting else { return }
        selected = address
        buildLink()
    }

    var sasDisplay: String {
        guard let sas, sas.count == 6 else { return sas ?? "" }
        let middle = sas.index(sas.startIndex, offsetBy: 3)
        return "\(sas[..<middle]) \(sas[middle...])"
    }

    // MARK: Handshake

    private func accept(_ connection: WebSocketConnection) {
        guard !busy, phase == .waiting else {
            connection.close()
            return
        }
        busy = true
        self.connection = connection
        Task {
            defer {
                self.busy = false
                self.connection = nil
            }
            do {
                try await run(connection)
            } catch {
                pairLog.info("pairing failed: \(error.localizedDescription, privacy: .public)")
                if case .paired = phase {
                    // Keep the success state; the session already closed.
                } else {
                    phase = .failed(error.localizedDescription)
                }
            }
            connection.close()
        }
    }

    private func run(_ connection: WebSocketConnection) async throws {
        try await connection.start()

        let helloData = try await receiveText(connection)
        guard Wire.tag(in: helloData) == "hello" else {
            throw TargetError.badMessage("not hello")
        }
        let hello = try Wire.decode(InHello.self, from: helloData)
        guard hello.proto == 1 else {
            try await sendError(connection, code: "version", message: "unsupported protocol")
            throw TargetError.badMessage("protocol \(hello.proto)")
        }
        guard
            let identityText = hello.identity,
            let identityData = Data(base64Encoded: identityText),
            let controller = PublicIdentity(bytes: identityData)
        else {
            throw TargetError.badMessage("missing controller identity")
        }
        guard hello.deviceID == controller.fingerprint.hex else {
            try await sendError(connection, code: "auth", message: "device id does not match identity")
            throw TargetError.identityChanged
        }

        let target = identity.publicIdentity
        let targetID = target.fingerprint.hex
        try await send(
            connection,
            OutHelloOk(
                proto: 1,
                deviceID: targetID,
                name: Host.current().localizedName ?? "Mac",
                capabilities: 0b11,
                identity: target.bytes.base64EncodedString()
            )
        )

        let ephemeral = EphemeralKey()
        try await send(
            connection,
            OutPairBegin(
                deviceID: targetID,
                identity: target.bytes.base64EncodedString(),
                ephemeral: ephemeral.publicKey.base64EncodedString(),
                nonce: nonce.base64EncodedString()
            )
        )

        let proofData = try await receiveText(connection)
        guard Wire.tag(in: proofData) == "pair_proof" else {
            throw TargetError.badMessage("not pair_proof")
        }
        let proof = try Wire.decode(InPairProof.self, from: proofData)
        guard
            let signature = Data(base64Encoded: proof.signature),
            let controllerEphemeral = Data(base64Encoded: proof.ephemeral),
            controllerEphemeral.count == 32
        else {
            throw TargetError.badSignature
        }

        let transcript = pairTranscript(
            controllerID: hello.deviceID,
            targetID: targetID,
            nonce: nonce,
            controllerSigning: controller.signing,
            targetSigning: target.signing,
            controllerEphemeral: controllerEphemeral,
            targetEphemeral: ephemeral.publicKey
        )
        guard controller.verify(transcript, signature: signature) else {
            try await sendError(connection, code: "auth", message: "bad signature")
            throw TargetError.badSignature
        }

        let shared = try ephemeral.agree(with: controllerEphemeral)
        let keys = deriveSession(shared: shared, transcript: transcript)
        sas = keys.sas
        phase = .confirming(sas: keys.sas)

        let commitData = try await receiveText(connection)
        guard Wire.tag(in: commitData) == "pair_commit" else {
            throw TargetError.badMessage("not pair_commit")
        }
        let commit = try Wire.decode(InPairCommit.self, from: commitData)
        guard commit.sas == keys.sas else {
            try await sendError(connection, code: "pairing", message: "sas mismatch")
            throw TargetError.badSignature
        }

        try await send(connection, PairCommit(sas: keys.sas))

        let peer = StoredPeer(
            deviceID: hello.deviceID,
            name: hello.name,
            signing: controller.signing,
            agreement: controller.agreement,
            pairedAt: UInt64(Date().timeIntervalSince1970)
        )
        PeerStore.upsert(peer)
        onPaired?()
        phase = .paired(name: hello.name)
        sas = keys.sas
        server?.stop()
        pairLog.info("paired with \(hello.name, privacy: .public)")
    }

    private func buildLink() {
        guard let selected else {
            link = ""
            qrMatrix = nil
            return
        }
        let code = PairingCode(
            fingerprint: identity.publicIdentity.fingerprint,
            nonce: nonce,
            flags: 0b11
        )
        link = "meshlink://pair?v=1&h=\(selected.host)&p=\(pairPort)&tp=\(targetPort)&d=\(code.encodedBase64URL)"
        qrMatrix = QRCode.matrix(for: link)
    }

    private func receiveText(_ connection: WebSocketConnection) async throws -> Data {
        let message = try await connection.receive()
        guard message.isText else { throw TargetError.badFrame }
        return message.data
    }

    private func send<T: Encodable>(_ connection: WebSocketConnection, _ value: T) async throws {
        try await connection.send(text: try Wire.encode(value))
    }

    private func sendError(_ connection: WebSocketConnection, code: String, message: String) async throws {
        try await send(connection, OutError(code: code, message: message))
    }
}

enum QRCode {
    private static let context = CIContext(options: [.useSoftwareRenderer: false])

    /// Return the QR module matrix without the encoder's built-in quiet zone.
    static func matrix(for text: String) -> [[Bool]]? {
        guard let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("H", forKey: "inputCorrectionLevel")
        guard let output = filter.outputImage else { return nil }
        let extent = output.extent
        let width = Int(extent.width)
        let height = Int(extent.height)
        guard width > 8, height > 8, width == height else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        context.render(
            output,
            toBitmap: &pixels,
            rowBytes: width * 4,
            bounds: CGRect(x: 0, y: 0, width: width, height: height),
            format: .RGBA8,
            colorSpace: CGColorSpaceCreateDeviceRGB()
        )
        var minX = width
        var maxX = -1
        var minY = height
        var maxY = -1
        for y in 0 ..< height {
            for x in 0 ..< width where pixels[(y * width + x) * 4] < 128 {
                if x < minX { minX = x }
                if x > maxX { maxX = x }
                if y < minY { minY = y }
                if y > maxY { maxY = y }
            }
        }
        guard maxX >= minX, maxY >= minY else { return nil }
        let side = maxX - minX + 1
        guard side == maxY - minY + 1 else { return nil }
        var rows = [[Bool]](repeating: [Bool](repeating: false, count: side), count: side)
        for y in 0 ..< side {
            for x in 0 ..< side {
                let offset = ((minY + y) * width + (minX + x)) * 4
                rows[y][x] = pixels[offset] < 128
            }
        }
        return rows
    }
}
