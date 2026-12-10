import AppKit
import CryptoKit
import Foundation
import MeshlinkKit
import Network
import os

private let targetLog = Logger(subsystem: "com.lalocornejo.meshlink.mac", category: "target")

enum TargetState: Equatable {
    case stopped
    case starting
    case live
    case failed(String)
}

enum TargetError: LocalizedError {
    case badMessage(String)
    case notPaired
    case identityChanged
    case badSignature
    case badFrame

    var errorDescription: String? {
        switch self {
        case .badMessage(let value): "Unexpected message: \(value)"
        case .notPaired: "This controller is not paired."
        case .identityChanged: "The controller identity does not match the stored key."
        case .badSignature: "The controller signature is invalid."
        case .badFrame: "The sealed frame is invalid."
        }
    }
}

/// One authenticated generation of the control channel.
actor ServerSealedChannel {
    private let connection: WebSocketConnection
    private var sealer: Sealer
    private var opener: Opener

    init(connection: WebSocketConnection, keys: SessionKeys) {
        self.connection = connection
        self.sealer = Sealer(
            key: keys.controlServerToClient,
            aad: Data("meshlink/control/s2c".utf8)
        )
        self.opener = Opener(
            key: keys.controlClientToServer,
            aad: Data("meshlink/control/c2s".utf8)
        )
    }

    func send(_ text: String) async throws {
        let sealed = try sealer.seal(Data(text.utf8))
        try await connection.send(binary: sealed)
    }

    func receive() async throws -> Data {
        while true {
            let message = try await connection.receive()
            guard !message.isText else { throw TargetError.badFrame }
            let plaintext = try opener.open(message.data)
            if Wire.tag(in: plaintext) == "pong" {
                continue
            }
            return plaintext
        }
    }
}

private struct FileTransfer {
    let handle: FileHandle
    let url: URL
    let name: String
    let expected: String
    var written: UInt64
}

/// Handles one controller connection from hello to close.
final class TargetSession: @unchecked Sendable {
    private let connection: WebSocketConnection
    private let identity: Identity
    private let injector: InputInjector
    private let peers: [StoredPeer]
    private let targetName: String
    private var sealed: ServerSealedChannel?
    private var transfers: [UInt64: FileTransfer] = [:]
    private var authenticatedPeer: StoredPeer?
    private var notified = false

    var onAuthenticated: ((StoredPeer, Data) -> Void)?
    var onClosed: ((StoredPeer) -> Void)?

    init(
        connection: WebSocketConnection,
        identity: Identity,
        injector: InputInjector,
        peers: [StoredPeer],
        targetName: String
    ) {
        self.connection = connection
        self.identity = identity
        self.injector = injector
        self.peers = peers
        self.targetName = targetName
    }

    func cancel() {
        connection.close()
    }

    func run() async {
        do {
            try await connection.start()
            let (peer, keys) = try await authenticate()
            authenticatedPeer = peer
            let channel = ServerSealedChannel(connection: connection, keys: keys)
            sealed = channel
            onAuthenticated?(peer, keys.inputClientToServer)
            notified = true
            targetLog.info("authenticated \(peer.name, privacy: .public)")
            try await loop(channel)
        } catch {
            targetLog.info("session ended: \(error.localizedDescription, privacy: .public)")
        }

        transfers.values.forEach { try? $0.handle.close() }
        transfers.removeAll()
        if let authenticatedPeer, notified {
            onClosed?(authenticatedPeer)
        }
        connection.close()
    }

    // MARK: Authentication

    private func authenticate() async throws -> (StoredPeer, SessionKeys) {
        let helloData = try await receiveText()
        guard Wire.tag(in: helloData) == "hello" else {
            throw TargetError.badMessage("not hello")
        }
        let hello = try Wire.decode(InHello.self, from: helloData)
        guard hello.proto == 1 else {
            try await sendError(code: "version", message: "unsupported protocol")
            throw TargetError.badMessage("protocol \(hello.proto)")
        }
        guard
            let identityText = hello.identity,
            let identityData = Data(base64Encoded: identityText),
            let controller = PublicIdentity(bytes: identityData)
        else {
            try await sendError(code: "auth", message: "missing controller identity")
            throw TargetError.badMessage("identity")
        }
        guard hello.deviceID == controller.fingerprint.hex else {
            try await sendError(code: "auth", message: "device id does not match identity")
            throw TargetError.identityChanged
        }
        guard let peer = peers.first(where: { $0.deviceID == hello.deviceID }) else {
            try await sendError(code: "auth", message: "controller is not paired")
            throw TargetError.notPaired
        }
        guard peer.signing == controller.signing else {
            try await sendError(code: "auth", message: "identity does not match the paired key")
            throw TargetError.identityChanged
        }

        let target = identity.publicIdentity
        let targetID = target.fingerprint.hex
        try await send(
            OutHelloOk(
                proto: 1,
                deviceID: targetID,
                name: targetName,
                capabilities: 0b11,
                identity: target.bytes.base64EncodedString()
            )
        )

        let challenge = Data((0 ..< 32).map { _ in UInt8.random(in: 0 ... 255) })
        let ephemeral = EphemeralKey()
        try await send(
            OutAuthChallenge(
                nonce: challenge.base64EncodedString(),
                ephemeral: ephemeral.publicKey.base64EncodedString()
            )
        )

        let responseData = try await receiveText()
        guard Wire.tag(in: responseData) == "auth_response" else {
            throw TargetError.badMessage("not auth_response")
        }
        let response = try Wire.decode(InAuthResponse.self, from: responseData)
        guard response.deviceID == peer.deviceID else {
            throw TargetError.identityChanged
        }
        guard
            let signature = Data(base64Encoded: response.signature),
            let controllerEphemeral = Data(base64Encoded: response.ephemeral),
            controllerEphemeral.count == 32
        else {
            throw TargetError.badSignature
        }

        let transcript = authTranscript(
            controllerID: peer.deviceID,
            targetID: targetID,
            challenge: challenge,
            controllerEphemeral: controllerEphemeral,
            targetEphemeral: ephemeral.publicKey
        )
        guard controller.verify(transcript, signature: signature) else {
            try await sendError(code: "auth", message: "bad signature")
            throw TargetError.badSignature
        }

        let shared = try ephemeral.agree(with: controllerEphemeral)
        let keys = deriveSession(shared: shared, transcript: transcript)
        try await send(OutAuthOk(deviceID: targetID))
        return (peer, keys)
    }

    // MARK: Control loop

    private func loop(_ channel: ServerSealedChannel) async throws {
        while true {
            let data = try await channel.receive()
            guard let tag = Wire.tag(in: data) else {
                targetLog.error("sealed frame without a tag")
                continue
            }
            switch tag {
            case "ping":
                let ping = try Wire.decode(InPing.self, from: data)
                try await sendSealed(OutPong(tsMS: ping.tsMS), channel)
            case "lease_request":
                let request = try Wire.decode(InLeaseRequest.self, from: data)
                try await sendSealed(
                    OutLeaseGrant(
                        lease: request.lease,
                        owner: authenticatedPeer?.deviceID ?? "",
                        ttlMS: 2_000
                    ),
                    channel
                )
            case "lease_release":
                _ = try Wire.decode(InLeaseRelease.self, from: data)
            case "key":
                let key = try Wire.decode(InKey.self, from: data)
                injector.key(usage: key.usage, modifiers: key.modifiers, down: key.down)
            case "button":
                let button = try Wire.decode(InButton.self, from: data)
                injector.button(
                    button: button.button,
                    down: button.down,
                    display: button.display,
                    x: button.x,
                    y: button.y
                )
            case "scroll":
                let scroll = try Wire.decode(InScroll.self, from: data)
                injector.scroll(dx: scroll.dx, dy: scroll.dy)
            case "text":
                let text = try Wire.decode(InText.self, from: data)
                injector.text(text.text)
            case "clipboard_request":
                let request = try Wire.decode(InClipboardRequest.self, from: data)
                try await sendClipboard(request, channel)
            case "clipboard_data":
                let clipboard = try Wire.decode(InClipboardData.self, from: data)
                try await setClipboard(clipboard)
            case "file_offer":
                let offer = try Wire.decode(InFileOffer.self, from: data)
                try await acceptFile(offer, channel)
            case "file_chunk":
                let chunk = try Wire.decode(InFileChunk.self, from: data)
                try writeChunk(chunk)
            case "file_done":
                let done = try Wire.decode(InFileDone.self, from: data)
                try await finishFile(done, channel)
            case "error":
                targetLog.error("controller error")
            default:
                targetLog.info("unhandled message \(tag, privacy: .public)")
            }
        }
    }

    // MARK: Clipboard

    private func sendClipboard(_ request: InClipboardRequest, _ channel: ServerSealedChannel) async throws {
        let text = await MainActor.run { NSPasteboard.general.string(forType: .string) } ?? ""
        guard request.kind == "text" || request.kind == "any", !text.isEmpty else {
            try await sendSealed(
                OutError(code: "clipboard", message: "clipboard is empty"),
                channel
            )
            return
        }
        try await sendSealed(
            OutClipboardData(kind: "text", data: Data(text.utf8).base64EncodedString()),
            channel
        )
    }

    private func setClipboard(_ clipboard: InClipboardData) async throws {
        guard clipboard.kind == "text", let data = Data(base64Encoded: clipboard.data),
              let text = String(data: data, encoding: .utf8)
        else {
            return
        }
        await MainActor.run {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
        }
    }

    // MARK: Files

    private func acceptFile(_ offer: InFileOffer, _ channel: ServerSealedChannel) async throws {
        let directory = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("meshlink", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)

        let safeName = URL(fileURLWithPath: offer.name).lastPathComponent
        var url = directory.appendingPathComponent(safeName.isEmpty ? "file" : safeName)
        if FileManager.default.fileExists(atPath: url.path) {
            let stem = url.deletingPathExtension().lastPathComponent
            let ext = url.pathExtension
            url = directory.appendingPathComponent(
                ext.isEmpty ? "\(stem)-\(Int(Date().timeIntervalSince1970))" : "\(stem)-\(Int(Date().timeIntervalSince1970)).\(ext)"
            )
        }

        FileManager.default.createFile(atPath: url.path, contents: nil)
        let handle = try FileHandle(forWritingTo: url)
        transfers[offer.transferID] = FileTransfer(
            handle: handle,
            url: url,
            name: safeName,
            expected: offer.sha256,
            written: 0
        )
        try await sendSealed(
            OutFileAccept(transferID: offer.transferID, offset: 0),
            channel
        )
        targetLog.info("receiving \(safeName, privacy: .public), \(offer.size) bytes")
    }

    private func writeChunk(_ chunk: InFileChunk) throws {
        guard var transfer = transfers[chunk.transferID],
              let data = Data(base64Encoded: chunk.data)
        else {
            return
        }
        if chunk.offset != transfer.written {
            try transfer.handle.seek(toOffset: chunk.offset)
        }
        try transfer.handle.write(contentsOf: data)
        transfer.written = chunk.offset + UInt64(data.count)
        transfers[chunk.transferID] = transfer
    }

    private func finishFile(_ done: InFileDone, _ channel: ServerSealedChannel) async throws {
        guard let transfer = transfers.removeValue(forKey: done.transferID) else { return }
        try transfer.handle.close()

        let digest = try SHA256.hash(data: Data(contentsOf: transfer.url))
            .map { String(format: "%02x", $0) }
            .joined()
        guard digest == done.sha256 else {
            try? FileManager.default.removeItem(at: transfer.url)
            try await sendSealed(
                OutError(code: "file", message: "checksum mismatch"),
                channel
            )
            return
        }
        try await sendSealed(
            OutFileDone(transferID: done.transferID, sha256: digest),
            channel
        )
        targetLog.info("file saved to \(transfer.url.path, privacy: .public)")
    }

    // MARK: Frames

    private func receiveText() async throws -> Data {
        let message = try await connection.receive()
        guard message.isText else { throw TargetError.badFrame }
        return message.data
    }

    private func send<T: Encodable>(_ value: T) async throws {
        try await connection.send(text: try Wire.encode(value))
    }

    private func sendSealed<T: Encodable>(_ value: T, _ channel: ServerSealedChannel) async throws {
        try await channel.send(try Wire.encode(value))
    }

    private func sendError(code: String, message: String) async throws {
        try await send(OutError(code: code, message: message))
    }
}

/// The Mac target: WebSocket control on 47800, sealed pointer UDP on 47801.
@MainActor
final class TargetServer {
    private(set) var state: TargetState = .stopped
    var onState: ((TargetState) -> Void)?
    var onSessions: ((Set<String>) -> Void)?

    private let identity: Identity
    private let injector = InputInjector()
    private let input = InputChannel()
    private let targetName = Host.current().localizedName ?? "Mac"
    private var server: WebSocketServer?
    private var udp: UDPServer?
    private var sessions: [String: TargetSession] = [:]

    let controlPort: UInt16 = 47_800
    let dataPort: UInt16 = 47_801

    init(identity: Identity) {
        self.identity = identity
    }

    func start() {
        guard state != .live else { return }
        setState(.starting)

        let udp = UDPServer()
        let input = self.input
        let injector = self.injector
        udp.onDatagram = { datagram in
            guard let packet = input.open(datagram), packet.kind == 0 else { return }
            injector.move(display: packet.display, x: packet.x, y: packet.y)
        }
        udp.onError = { [weak self] message in
            Task { @MainActor in self?.setState(.failed(message)) }
        }

        do {
            try udp.start(port: dataPort)
        } catch {
            setState(.failed(error.localizedDescription))
            return
        }
        self.udp = udp

        let server = WebSocketServer()
        server.onConnection = { [weak self] connection in
            Task { @MainActor in self?.accept(connection) }
        }
        server.onState = { [weak self] state in
            Task { @MainActor in self?.handleListener(state) }
        }

        do {
            try server.start(port: controlPort)
        } catch {
            udp.stop()
            setState(.failed(error.localizedDescription))
            return
        }
        self.server = server
    }

    func stop() {
        server?.stop()
        udp?.stop()
        server = nil
        udp = nil
        sessions.values.forEach { $0.cancel() }
        sessions.removeAll()
        input.clear()
        onSessions?([])
        setState(.stopped)
    }

    private func accept(_ connection: WebSocketConnection) {
        let peers = PeerStore.load()
        let session = TargetSession(
            connection: connection,
            identity: identity,
            injector: injector,
            peers: peers,
            targetName: targetName
        )
        session.onAuthenticated = { [weak self] peer, key in
            Task { @MainActor in
                guard let self else { return }
                self.sessions[peer.deviceID] = session
                self.input.activate(peer: peer.deviceID, key: key)
                self.onSessions?(Set(self.sessions.keys))
            }
        }
        session.onClosed = { [weak self] peer in
            Task { @MainActor in
                guard let self else { return }
                self.sessions.removeValue(forKey: peer.deviceID)
                self.input.deactivate(peer: peer.deviceID)
                self.onSessions?(Set(self.sessions.keys))
            }
        }
        Task {
            await session.run()
        }
    }

    private func handleListener(_ state: NWListener.State) {
        switch state {
        case .ready:
            setState(.live)
            targetLog.info("target listening on \(self.controlPort)")
        case .failed(let error):
            udp?.stop()
            setState(.failed(error.localizedDescription))
        case .cancelled:
            if self.state == .live {
                setState(.stopped)
            }
        default:
            break
        }
    }

    private func setState(_ state: TargetState) {
        self.state = state
        onState?(state)
    }
}
