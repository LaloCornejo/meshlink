import AppKit
import Carbon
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
    let partURL: URL
    let name: String
    let expected: String
    var written: UInt64
}

/// Handles one controller connection from hello to close.
final class TargetSession: @unchecked Sendable {
    private let connection: WebSocketConnection
    private let identity: Identity
    private let injector: InputInjector
    private let input: InputChannel
    private let lease: TargetLease
    private let peers: [StoredPeer]
    private let targetName: String
    private var sealed: ServerSealedChannel?
    private var inputKey: Data?
    private var mediaKey: Data?
    private var transfers: [UInt64: FileTransfer] = [:]
    private var authenticatedPeer: StoredPeer?
    private var notified = false
    private var holdsLease = false

    var onAuthenticated: ((StoredPeer, Data) -> Void)?
    var onClosed: ((StoredPeer) -> Void)?
    var onLease: ((Bool) -> Void)?
    var onVideoStart: ((UInt8, UInt8, String, UInt8, Data) -> Void)?
    var onVideoStop: (() -> Void)?

    init(
        connection: WebSocketConnection,
        identity: Identity,
        injector: InputInjector,
        input: InputChannel,
        lease: TargetLease,
        peers: [StoredPeer],
        targetName: String
    ) {
        self.connection = connection
        self.identity = identity
        self.injector = injector
        self.input = input
        self.lease = lease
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
            inputKey = keys.inputClientToServer
            mediaKey = keys.mediaServerToClient
            let channel = ServerSealedChannel(connection: connection, keys: keys)
            sealed = channel
            onAuthenticated?(peer, keys.inputClientToServer)
            notified = true
            targetLog.info("authenticated \(peer.name, privacy: .public)")
            let watcher = await MainActor.run { ClipboardWatcher(channel: channel) }
            await watcher.start()
            defer { Task { @MainActor in watcher.stop() } }
            try await loop(channel, watcher: watcher)
        } catch {
            targetLog.info("session ended: \(error.localizedDescription, privacy: .public)")
        }

        transfers.values.forEach { try? $0.handle.close() }
        transfers.removeAll()
        if let authenticatedPeer, notified {
            lease.release(peer: authenticatedPeer.deviceID)
            input.deactivate(peer: authenticatedPeer.deviceID)
            injector.releaseAll()
            if holdsLease {
                holdsLease = false
                onLease?(false)
            }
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

    func revoke(lease: UInt64, reason: String = "local user reclaimed the pointer") {
        guard let sealed else { return }
        Task {
            try? await sealed.send(
                try Wire.encode(
                    OutLeaseRevoke(
                        lease: lease,
                        reason: reason
                    )
                )
            )
        }
    }

    private func loop(
        _ channel: ServerSealedChannel,
        watcher: ClipboardWatcher
    ) async throws {
        while true {
            let data = try await channel.receive()
            guard let tag = Wire.tag(in: data) else {
                targetLog.error("sealed frame without a tag")
                continue
            }
            let peerID = authenticatedPeer?.deviceID ?? ""
            let owned = lease.isOwner(peerID)
            switch tag {
            case "ping":
                let ping = try Wire.decode(InPing.self, from: data)
                try await sendSealed(OutPong(tsMS: ping.tsMS), channel)
            case "lease_request":
                let request = try Wire.decode(InLeaseRequest.self, from: data)
                if IsSecureEventInputEnabled() {
                    try await sendSealed(
                        OutLeaseDenied(
                            lease: request.lease,
                            owner: "local",
                            reason: "secure input is active"
                        ),
                        channel
                    )
                    continue
                }
                switch lease.request(peer: peerID, lease: request.lease) {
                case .granted:
                    if let inputKey {
                        input.activate(peer: peerID, key: inputKey)
                    }
                    if !holdsLease {
                        holdsLease = true
                        onLease?(true)
                    }
                    try await sendSealed(
                        OutLeaseGrant(
                            lease: request.lease,
                            owner: peerID,
                            ttlMS: 2_000
                        ),
                        channel
                    )
                case .denied(let owner):
                    try await sendSealed(
                        OutLeaseDenied(
                            lease: request.lease,
                            owner: owner,
                            reason: "another controller owns the pointer"
                        ),
                        channel
                    )
                }
            case "lease_release":
                let release = try Wire.decode(InLeaseRelease.self, from: data)
                lease.release(peer: peerID, lease: release.lease)
                input.deactivate(peer: peerID)
                injector.releaseAll()
                if holdsLease {
                    holdsLease = false
                    onLease?(false)
                }
            case "key":
                guard owned else { continue }
                let key = try Wire.decode(InKey.self, from: data)
                injector.key(usage: key.usage, modifiers: key.modifiers, down: key.down)
            case "button":
                guard owned else { continue }
                let button = try Wire.decode(InButton.self, from: data)
                injector.button(
                    button: button.button,
                    down: button.down,
                    display: button.display,
                    x: button.x,
                    y: button.y
                )
            case "scroll":
                guard owned else { continue }
                let scroll = try Wire.decode(InScroll.self, from: data)
                injector.scroll(dx: scroll.dx, dy: scroll.dy)
            case "text":
                guard owned else { continue }
                let text = try Wire.decode(InText.self, from: data)
                injector.text(text.text)
            case "video_start":
                let video = try Wire.decode(InVideoStart.self, from: data)
                guard CGPreflightScreenCaptureAccess() else {
                    _ = CGRequestScreenCaptureAccess()
                    try await sendSealed(
                        OutError(
                            code: "permission",
                            message: "Screen Recording permission is required"
                        ),
                        channel
                    )
                    continue
                }
                if let mediaKey {
                    onVideoStart?(
                        video.fps,
                        video.quality,
                        video.codec ?? "mjpeg",
                        video.display ?? 0,
                        mediaKey
                    )
                }
            case "video_stop":
                _ = try? Wire.decode(InVideoStop.self, from: data)
                onVideoStop?()
            case "clipboard_request":
                let request = try Wire.decode(InClipboardRequest.self, from: data)
                try await sendClipboard(request, channel)
            case "clipboard_data":
                let clipboard = try Wire.decode(InClipboardData.self, from: data)
                try await setClipboard(clipboard, watcher: watcher)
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
        let content: (kind: String, data: Data)? = await MainActor.run {
            let pasteboard = NSPasteboard.general
            if request.kind == "text" || request.kind == "any" {
                if let text = pasteboard.string(forType: .string), !text.isEmpty {
                    return ("text", Data(text.utf8))
                }
            }
            if request.kind == "png" || request.kind == "any" {
                if let png = pasteboard.data(forType: .png) {
                    return ("png", png)
                }
                if let tiff = pasteboard.data(forType: .tiff),
                   let rep = NSBitmapImageRep(data: tiff),
                   let png = rep.representation(using: .png, properties: [:]) {
                    return ("png", png)
                }
            }
            return nil
        }
        guard let content else {
            try await sendSealed(
                OutError(code: "clipboard", message: "clipboard is empty"),
                channel
            )
            return
        }
        try await sendSealed(
            OutClipboardData(
                kind: content.kind,
                data: content.data.base64EncodedString()
            ),
            channel
        )
    }

    private func setClipboard(
        _ clipboard: InClipboardData,
        watcher: ClipboardWatcher
    ) async throws {
        guard let data = Data(base64Encoded: clipboard.data) else { return }
        await MainActor.run {
            let pasteboard = NSPasteboard.general
            pasteboard.clearContents()
            switch clipboard.kind {
            case "png":
                pasteboard.setData(data, forType: .png)
            case "text":
                if let text = String(data: data, encoding: .utf8) {
                    pasteboard.setString(text, forType: .string)
                }
            default:
                break
            }
            watcher.suppress()
        }
    }

    // MARK: Files

    private func acceptFile(_ offer: InFileOffer, _ channel: ServerSealedChannel) async throws {
        let directory = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("meshlink", isDirectory: true)
        let parts = directory.appendingPathComponent(".parts", isDirectory: true)
        try FileManager.default.createDirectory(at: parts, withIntermediateDirectories: true)

        let safeName = URL(fileURLWithPath: offer.name).lastPathComponent
        let partURL = parts.appendingPathComponent("\(offer.sha256).part")
        var offset = UInt64(
            (try? FileManager.default.attributesOfItem(atPath: partURL.path)[.size] as? NSNumber)?
                .uint64Value ?? 0
        )
        if offset > offer.size {
            try? FileManager.default.removeItem(at: partURL)
            offset = 0
        }
        if !FileManager.default.fileExists(atPath: partURL.path) {
            FileManager.default.createFile(atPath: partURL.path, contents: nil)
        }
        let handle = try FileHandle(forWritingTo: partURL)
        try handle.seek(toOffset: offset)

        var url = directory.appendingPathComponent(safeName.isEmpty ? "file" : safeName)
        if FileManager.default.fileExists(atPath: url.path) {
            let stem = url.deletingPathExtension().lastPathComponent
            let ext = url.pathExtension
            url = directory.appendingPathComponent(
                ext.isEmpty ? "\(stem)-\(Int(Date().timeIntervalSince1970))" : "\(stem)-\(Int(Date().timeIntervalSince1970)).\(ext)"
            )
        }

        transfers[offer.transferID] = FileTransfer(
            handle: handle,
            url: url,
            partURL: partURL,
            name: safeName,
            expected: offer.sha256,
            written: offset
        )
        try await sendSealed(
            OutFileAccept(transferID: offer.transferID, offset: offset),
            channel
        )
        targetLog.info(
            "receiving \(safeName, privacy: .public), \(offer.size) bytes at \(offset)"
        )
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

        let digest = try SHA256.hash(data: Data(contentsOf: transfer.partURL))
            .map { String(format: "%02x", $0) }
            .joined()
        guard digest == done.sha256 else {
            try? FileManager.default.removeItem(at: transfer.partURL)
            try await sendSealed(
                OutError(code: "file", message: "checksum mismatch"),
                channel
            )
            return
        }

        var finalURL = transfer.url
        if FileManager.default.fileExists(atPath: finalURL.path) {
            let stem = finalURL.deletingPathExtension().lastPathComponent
            let ext = finalURL.pathExtension
            let suffix = Int(Date().timeIntervalSince1970)
            finalURL = finalURL.deletingLastPathComponent().appendingPathComponent(
                ext.isEmpty ? "\(stem)-\(suffix)" : "\(stem)-\(suffix).\(ext)"
            )
        }
        try FileManager.default.moveItem(at: transfer.partURL, to: finalURL)
        try await sendSealed(
            OutFileDone(transferID: done.transferID, sha256: digest),
            channel
        )
        targetLog.info("file saved to \(finalURL.path, privacy: .public)")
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
    var onLease: ((Bool) -> Void)?
    var onVideoStart: ((UInt8, UInt8, String, UInt8, Data) -> Void)?
    var onVideoStop: (() -> Void)?
    private var inboundLeaseActive = false

    private let identity: Identity
    private let injector = InputInjector()
    private let input = InputChannel()
    private let lease = TargetLease()
    private let targetName = Host.current().localizedName ?? "Mac"
    private var server: WebSocketServer?
    private var udp: UDPServer?
    private var sessions: [String: TargetSession] = [:]
    private var homeTimer: Timer?
    private var homeLatch = false
    private var videoSender: ScreenSender?

    let controlPort: UInt16 = 47_800
    let dataPort: UInt16 = 47_801

    init(identity: Identity) {
        self.identity = identity
    }

    func setOutboundBlocked(_ blocked: Bool) {
        lease.setBlocked(blocked)
    }

    func start() {
        guard state != .live else { return }
        setState(.starting)

        let udp = UDPServer()
        let input = self.input
        let injector = self.injector
        udp.onDatagram = { datagram, source in
            guard let packet = input.open(datagram), packet.kind == 0 else { return }
            injector.move(display: packet.display, x: packet.x, y: packet.y)
            udp.remember(source)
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
        startHomeWatcher()
    }

    func stop() {
        homeTimer?.invalidate()
        homeTimer = nil
        server?.stop()
        udp?.stop()
        server = nil
        udp = nil
        sessions.values.forEach { $0.cancel() }
        sessions.removeAll()
        input.clear()
        stopVideo()
        _ = lease.revoke()
        onSessions?([])
        setState(.stopped)
    }

    private func accept(_ connection: WebSocketConnection) {
        let peers = PeerStore.load()
        let session = TargetSession(
            connection: connection,
            identity: identity,
            injector: injector,
            input: input,
            lease: lease,
            peers: peers,
            targetName: targetName
        )
        session.onAuthenticated = { [weak self] peer, key in
            Task { @MainActor in
                guard let self else { return }
                self.sessions[peer.deviceID] = session
                self.onSessions?(Set(self.sessions.keys))
            }
        }
        session.onClosed = { [weak self] peer in
            Task { @MainActor in
                guard let self else { return }
                self.sessions.removeValue(forKey: peer.deviceID)
                self.input.deactivate(peer: peer.deviceID)
                self.lease.release(peer: peer.deviceID)
                self.leaseChanged(false)
                self.stopVideo()
                self.onSessions?(Set(self.sessions.keys))
            }
        }
        session.onLease = { [weak self] active in
            Task { @MainActor in
                self?.leaseChanged(active)
            }
        }
        session.onVideoStart = { [weak self] fps, quality, codec, display, key in
            Task { @MainActor in
                self?.startVideo(
                    fps: fps,
                    quality: quality,
                    codec: codec,
                    display: display,
                    key: key
                )
            }
        }
        session.onVideoStop = { [weak self] in
            Task { @MainActor in
                self?.stopVideo()
            }
        }
        Task {
            await session.run()
        }
    }

    private func startVideo(
        fps: UInt8,
        quality: UInt8,
        codec: String,
        display: UInt8,
        key: Data
    ) {
        guard let udp else { return }
        videoSender?.stop()
        let sender = ScreenSender(udp: udp, key: key)
        sender.start(fps: fps, quality: quality, codec: codec, display: display)
        videoSender = sender
        targetLog.info("screen stream started on display \(display)")
    }

    private func stopVideo() {
        videoSender?.stop()
        videoSender = nil
    }

    private func leaseChanged(_ active: Bool) {
        if active {
            if !inboundLeaseActive {
                inboundLeaseActive = true
                onLease?(true)
            }
        } else if inboundLeaseActive {
            inboundLeaseActive = false
            onLease?(false)
        }
    }

    private func startHomeWatcher() {
        homeTimer?.invalidate()
        homeTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.pollHome()
            }
        }
    }

    private func pollHome() {
        if IsSecureEventInputEnabled(), let revoked = lease.revoke() {
            input.deactivate(peer: revoked.peer)
            sessions[revoked.peer]?.revoke(
                lease: revoked.lease,
                reason: "the target entered secure input"
            )
            injector.releaseAll()
            leaseChanged(false)
            targetLog.info("secure input released the pointer")
        }
        if let expired = lease.expire() {
            input.deactivate(peer: expired.peer)
            sessions[expired.peer]?.revoke(lease: expired.lease)
            injector.releaseAll()
            leaseChanged(false)
            targetLog.info("input lease expired")
        }

        let flags = CGEventSource.flagsState(.combinedSessionState)
        let down = CGEventSource.keyState(.combinedSessionState, key: 0x04)
            && flags.contains(.maskControl)
            && flags.contains(.maskAlternate)
        if down, !homeLatch {
            reclaim()
        }
        homeLatch = down
    }

    private func reclaim() {
        guard let revoked = lease.revoke() else { return }
        input.deactivate(peer: revoked.peer)
        sessions[revoked.peer]?.revoke(lease: revoked.lease)
        injector.releaseAll()
        leaseChanged(false)
        let bounds = CGDisplayBounds(CGMainDisplayID())
        CGWarpMouseCursorPosition(CGPoint(x: bounds.midX, y: bounds.midY))
        CGDisplayShowCursor(CGMainDisplayID())
        targetLog.info("home reclaimed the pointer")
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
