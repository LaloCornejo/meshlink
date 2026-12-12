import AppKit
import ApplicationServices
import CoreGraphics
import Carbon
import CryptoKit
import Foundation
import MeshlinkKit
import Network
import os

private let edgeLog = Logger(subsystem: "com.lalocornejo.meshlink.mac", category: "edge")

/// Seals controller frames for an edge session.
actor ClientSealedChannel {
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

    func receive() async throws -> Data {
        while true {
            let data = try await channel.receiveBinary()
            let plaintext = try opener.open(data)
            if Wire.tag(in: plaintext) == "pong" {
                continue
            }
            return plaintext
        }
    }
}

/// Sends sealed pointer samples to the neighbor's UDP port.
final class EdgeUDPSender: @unchecked Sendable {
    private let connection: NWConnection
    private let sealer: InputDatagramSealer
    private let queue = DispatchQueue(label: "meshlink.edge.udp")
    private let lock = NSLock()
    private var sequence: UInt32 = 0
    var onMedia: ((Data) -> Void)?

    init(host: String, key: Data) {
        sealer = InputDatagramSealer(key: key)
        connection = NWConnection(
            host: NWEndpoint.Host(host),
            port: NWEndpoint.Port(rawValue: 47_801)!,
            using: .udp
        )
    }

    func start() {
        connection.start(queue: queue)
        receive()
    }

    private func receive() {
        connection.receiveMessage { [weak self] data, _, _, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.onMedia?(data)
            }
            if error == nil {
                self.receive()
            }
        }
    }

    func stop() {
        connection.cancel()
    }

    func sendMove(display: UInt8, x: UInt16, y: UInt16) {
        lock.lock()
        sequence &+= 1
        let current = sequence
        lock.unlock()

        let packet = MeshlinkKit.InputPacket(
            sequence: current,
            timestampMS: UInt32(truncatingIfNeeded: UInt64(Date().timeIntervalSince1970 * 1000)),
            display: display,
            x: x,
            y: y
        )
        guard let blob = try? sealer.seal(packet) else { return }
        connection.send(content: blob, completion: .contentProcessed { _ in })
    }
}

/// Dials a paired computer and forwards local input while the pointer is on it.
@MainActor
final class EdgeClient {
    enum State: Equatable {
        case idle
        case connecting
        case live
        case failed(String)
    }

    private(set) var state: State = .idle
    var onState: ((State) -> Void)?
    var onDisplays: (([TargetDisplay]) -> Void)?
    var onLease: ((Bool) -> Void)?
    var onLayout: ((InLayout) -> Void)?
    var onClipboard: ((String) -> Void)?
    var onNotice: ((String) -> Void)?
    var onFrame: ((NSImage) -> Void)?
    var onFile: ((String) -> Void)?

    private let target: TargetRecord
    private let identity: Identity
    private let side: ScreenEdge
    private let display: UInt8
    private var videoDisplay: UInt8
    private var control: ControlChannel?
    private var sealed: ClientSealedChannel?
    private var udp: EdgeUDPSender?
    private var fastMoves: EdgeMoveSender?
    private var capture: EdgeCapture?
    private var eventTask: Task<Void, Never>?
    private var continuation: AsyncStream<EdgeEvent>.Continuation?
    private var pressedKeys: Set<UInt16> = []
    private var pressedButtons: Set<Int> = []
    private var cursorX: UInt16 = 0
    private var cursorY: UInt16 = 32_768
    private var moveCount = 0
    private var cursorHidden = false
    private var hideCalls = 0
    private var lastHide = Date.distantPast
    private var lease: UInt64 = 0
    private var ownsLease = false
    private var awaitingLease = false
    private var pendingEnter: (UInt16, UInt16)?
    private var lastGrant = Date()
    private var secureInput = false
    private var controlTask: Task<Void, Never>?
    private var renewalTask: Task<Void, Never>?
    private var layoutTask: Task<Void, Never>?
    private var retryTask: Task<Void, Never>?
    private var retryCount = 0
    private var stopped = false
    private var pendingFile: URL?
    private var mediaKey: Data?
    private var mediaOpener: MediaOpener?
    private var frameBuffer = Data()
    private var frameTimestamp: UInt32 = 0
    private var hasFrameTimestamp = false
    private var currentQuality: UInt8 = 55
    private var lastFrameAt = Date()
    private var frameCounter = 0
    private var frameIntervalTotal: TimeInterval = 0
    private var fileAccepts: [UInt64: CheckedContinuation<UInt64, Never>] = [:]
    private var fileDones: [UInt64: CheckedContinuation<Void, Never>] = [:]
    private var pendingAccepts: [UInt64: UInt64] = [:]
    private var pendingDones: Set<UInt64> = []

    init(target: TargetRecord, identity: Identity, side: ScreenEdge, display: UInt8 = 0) {
        self.target = target
        self.identity = identity
        self.side = side
        self.display = display
        videoDisplay = display
    }

    func start() {
        guard state != .connecting, state != .live else { return }
        stopped = false
        setState(.connecting)
        Task {
            await connect()
        }
    }

    func stop() {
        stopped = true
        retryTask?.cancel()
        retryTask = nil
        pendingFile = nil
        if ownsLease, let sealed {
            let ending = lease
            Task {
                try? await sealed.send(try Wire.encode(OutLeaseRelease(lease: ending)))
            }
        }
        controlTask?.cancel()
        controlTask = nil
        renewalTask?.cancel()
        renewalTask = nil
        layoutTask?.cancel()
        layoutTask = nil
        stopScreen()
        setOwning(false)
        awaitingLease = false
        pendingEnter = nil
        continuation?.finish()
        continuation = nil
        eventTask?.cancel()
        eventTask = nil
        capture?.stop()
        capture = nil
        udp?.stop()
        udp = nil
        if let control {
            Task { await control.close() }
        }
        control = nil
        sealed = nil
        pressedKeys.removeAll()
        pressedButtons.removeAll()
        showCursor()
        setState(.idle)
    }

    private func connect() async {
        do {
            guard AXIsProcessTrusted() else { throw EdgeError.accessibility }
            guard let host = target.host else {
                throw TargetError.badMessage("target URL has no host")
            }

            let control = ControlChannel()
            self.control = control
            guard let url = URL(string: target.url) else {
                throw TargetError.badMessage("target URL is invalid")
            }
            await control.connect(to: url)

            let publicIdentity = identity.publicIdentity
            let deviceID = publicIdentity.fingerprint.hex
            try await control.send(
                text: try Wire.encode(
                    OutClientHello(
                        proto: 1,
                        deviceID: deviceID,
                        name: Host.current().localizedName ?? "Mac",
                        capabilities: 0b11,
                        identity: publicIdentity.bytes.base64EncodedString()
                    )
                )
            )

            let helloText = try await control.receive()
            guard Wire.tag(in: Data(helloText.utf8)) == "hello_ok" else {
                throw TargetError.badMessage("expected hello_ok")
            }
            let hello = try Wire.decode(ClientHelloOk.self, from: Data(helloText.utf8))
            guard hello.deviceID == target.deviceID else {
                throw TargetError.identityChanged
            }
            guard
                let identityText = hello.identity,
                let targetData = Data(base64Encoded: identityText),
                let targetIdentity = PublicIdentity(bytes: targetData),
                targetIdentity.signing == target.signing
            else {
                throw TargetError.identityChanged
            }

            let challengeText = try await control.receive()
            guard Wire.tag(in: Data(challengeText.utf8)) == "auth_challenge" else {
                throw TargetError.badMessage("expected auth_challenge")
            }
            let challenge = try Wire.decode(ClientAuthChallenge.self, from: Data(challengeText.utf8))
            guard
                let nonce = Data(base64Encoded: challenge.nonce),
                let targetEphemeral = Data(base64Encoded: challenge.ephemeral),
                targetEphemeral.count == 32
            else {
                throw TargetError.badSignature
            }

            let ephemeral = EphemeralKey()
            let transcript = authTranscript(
                controllerID: deviceID,
                targetID: target.deviceID,
                challenge: nonce,
                controllerEphemeral: ephemeral.publicKey,
                targetEphemeral: targetEphemeral
            )
            let signature = try identity.sign(transcript)
            try await control.send(
                text: try Wire.encode(
                    OutClientAuthResponse(
                        deviceID: deviceID,
                        signature: signature.base64EncodedString(),
                        ephemeral: ephemeral.publicKey.base64EncodedString()
                    )
                )
            )

            let okText = try await control.receive()
            guard Wire.tag(in: Data(okText.utf8)) == "auth_ok" else {
                throw TargetError.badMessage("expected auth_ok")
            }
            let ok = try Wire.decode(ClientAuthOk.self, from: Data(okText.utf8))
            guard ok.deviceID == target.deviceID else {
                throw TargetError.identityChanged
            }

            let shared = try ephemeral.agree(with: targetEphemeral)
            let keys = deriveSession(shared: shared, transcript: transcript)
            let sealed = ClientSealedChannel(channel: control, keys: keys)
            self.sealed = sealed

            let udp = EdgeUDPSender(host: host, key: keys.inputClientToServer)
            let opener = MediaOpener(key: keys.mediaServerToClient)
            self.mediaKey = keys.mediaServerToClient
            self.mediaOpener = opener
            udp.onMedia = { [weak self] data in
                Task { @MainActor in
                    self?.ingestMedia(data)
                }
            }
            udp.start()
            self.udp = udp
            self.fastMoves = EdgeMoveSender(udp: udp, display: display)
            NSLog("meshlink edge UDP to %@:47801", host)

            var continuation: AsyncStream<EdgeEvent>.Continuation!
            let stream = AsyncStream<EdgeEvent> { continuation = $0 }
            self.continuation = continuation

            eventTask = Task { [weak self] in
                guard let self else { return }
                for await event in stream {
                    await self.handle(event)
                }
            }

            controlTask = Task { [weak self] in
                await self?.readControl(sealed)
            }
            renewalTask = Task { [weak self] in
                await self?.renewLoop()
            }
            layoutTask = Task { [weak self] in
                while !Task.isCancelled {
                    guard let self, let sealed = self.sealed else { return }
                    try? await sealed.send(try Wire.encode(OutLayoutRequest()))
                    try? await Task.sleep(nanoseconds: 2_000_000_000)
                }
            }
            try? await sealed.send(try Wire.encode(OutDisplayListRequest()))
            installCapture()
            NSLog("meshlink edge capture started")

            retryCount = 0
            setState(.live)
            edgeLog.info("edge live with \(self.target.name, privacy: .public)")
            retryPendingFile()
        } catch {
            edgeLog.error("edge failed: \(error.localizedDescription, privacy: .public)")
            fail(error.localizedDescription)
        }
    }

    private func handle(_ event: EdgeEvent) async {
        guard let sealed, let udp else { return }
        do {
            switch event {
            case .enter(let x, let y):
                cursorX = normalized(x)
                cursorY = normalized(y)
                ensureCursorHidden()
                if ownsLease {
                    fastMoves?.jump(x: cursorX, y: cursorY)
                } else if !awaitingLease {
                    lease = max(lease &+ 1, UInt64(Date().timeIntervalSince1970 * 1000))
                    awaitingLease = true
                    pendingEnter = (cursorX, cursorY)
                    try await sealed.send(try Wire.encode(OutLeaseRequest(lease: lease)))
                    NSLog("meshlink edge requested pointer lease")
                }
                NSLog("meshlink edge enter x=%.3f y=%.3f", x, y)
            case .move(let x, let y):
                cursorX = normalized(x)
                cursorY = normalized(y)
                ensureCursorHidden()
                fastMoves?.move(x: cursorX, y: cursorY)
                moveCount += 1
            case .button(let button, let down):
                ensureCursorHidden()
                guard ownsLease else { return }
                if down {
                    pressedButtons.insert(button)
                } else {
                    pressedButtons.remove(button)
                }
                let position = fastMoves?.cursor() ?? (cursorX, cursorY)
                try await sealed.send(
                    try Wire.encode(
                        OutButton(
                            button: UInt8(button),
                            down: down,
                            display: UInt32(display),
                            x: position.0,
                            y: position.1
                        )
                    )
                )
            case .scroll(let dx, let dy):
                ensureCursorHidden()
                guard ownsLease else { return }
                try await sealed.send(
                    try Wire.encode(OutScroll(display: UInt32(display), dx: dx, dy: dy))
                )
            case .key(let usage, let down):
                ensureCursorHidden()
                guard ownsLease else { return }
                if down {
                    pressedKeys.insert(usage)
                } else {
                    pressedKeys.remove(usage)
                }
                try await sealed.send(
                    try Wire.encode(OutKey(usage: usage, modifiers: 0, down: down))
                )
            case .exit, .releaseAll:
                if ownsLease {
                    try await releaseAll(sealed)
                    try await sealed.send(try Wire.encode(OutLeaseRelease(lease: lease)))
                }
                setOwning(false)
                awaitingLease = false
                pendingEnter = nil
                showCursor()
            }
        } catch {
            NSLog("meshlink edge send failed: %@", error.localizedDescription)
            fail(error.localizedDescription)
        }
    }

    private func readControl(_ sealed: ClientSealedChannel) async {
        while !Task.isCancelled {
            do {
                let data = try await sealed.receive()
                guard let tag = Wire.tag(in: data) else { continue }
                switch tag {
                case "lease_grant":
                    let grant = try Wire.decode(ClientLeaseGrant.self, from: data)
                    guard grant.lease == lease else { continue }
                    setOwning(true)
                    awaitingLease = false
                    lastGrant = Date()
                    ensureCursorHidden()
                    if let pending = pendingEnter {
                        pendingEnter = nil
                        fastMoves?.jump(x: pending.0, y: pending.1)
                    }
                case "lease_denied":
                    let denied = try Wire.decode(ClientLeaseDenied.self, from: data)
                    guard denied.lease == lease else { continue }
                    returnLocal(denied.reason)
                case "lease_revoke":
                    let revoke = try Wire.decode(ClientLeaseRevoke.self, from: data)
                    guard revoke.lease == lease else { continue }
                    returnLocal(revoke.reason)
                case "display_list":
                    let list = try Wire.decode(InDisplayList.self, from: data)
                    onDisplays?(list.displays)
                case "layout":
                    let layout = try Wire.decode(InLayout.self, from: data)
                    onLayout?(layout)
                case "file_accept":
                    let accept = try Wire.decode(InFileAccept.self, from: data)
                    if let continuation = fileAccepts.removeValue(forKey: accept.transferID) {
                        continuation.resume(returning: accept.offset)
                    } else {
                        pendingAccepts[accept.transferID] = accept.offset
                    }
                case "file_done":
                    let done = try Wire.decode(InFileDone.self, from: data)
                    if let continuation = fileDones.removeValue(forKey: done.transferID) {
                        continuation.resume()
                    } else {
                        pendingDones.insert(done.transferID)
                    }
                case "clipboard_data":
                    let clipboard = try Wire.decode(InClipboardData.self, from: data)
                    guard let payload = Data(base64Encoded: clipboard.data) else {
                        continue
                    }
                    let pasteboard = NSPasteboard.general
                    pasteboard.clearContents()
                    if clipboard.kind == "png" {
                        pasteboard.setData(payload, forType: .png)
                    } else if let text = String(data: payload, encoding: .utf8) {
                        pasteboard.setString(text, forType: .string)
                    }
                    onClipboard?("Clipboard received.")
                case "error":
                    let error = try Wire.decode(InError.self, from: data)
                    edgeLog.error("target error \(error.code, privacy: .public)")
                    if error.code == "clipboard" {
                        onClipboard?(error.message)
                    }
                default:
                    break
                }
            } catch {
                if state == .live || state == .connecting {
                    fail(error.localizedDescription)
                }
                return
            }
        }
    }

    private func renewLoop() async {
        while !Task.isCancelled {
            try? await Task.sleep(nanoseconds: 400_000_000)
            guard !Task.isCancelled else { return }
            if IsSecureEventInputEnabled() {
                if !secureInput {
                    secureInput = true
                    let hadLease = ownsLease
                    if hadLease, let sealed {
                        try? await sealed.send(
                            try Wire.encode(OutLeaseRelease(lease: lease))
                        )
                    }
                    returnLocal("the Mac entered secure input", warp: hadLease)
                }
                if capture != nil {
                    capture?.stop()
                    capture = nil
                }
                continue
            }
            if secureInput {
                secureInput = false
                installCapture()
            }
            guard let sealed else { return }
            if ownsLease {
                if Date().timeIntervalSince(lastGrant) > 1.5 {
                    returnLocal("the pointer lease timed out")
                    continue
                }
                try? await sealed.send(try Wire.encode(OutLeaseRequest(lease: lease)))
            } else if awaitingLease {
                try? await sealed.send(try Wire.encode(OutLeaseRequest(lease: lease)))
            }
        }
    }

    private func installCapture() {
        guard let continuation else { return }
        let bounds = CGDisplayBounds(CGMainDisplayID())
        let fast = fastMoves
        let capture = EdgeCapture(side: side, bounds: bounds) { event in
            // Moves leave from the tap thread. Sending them through the main
            // actor lets SwiftUI work batch them into visible jumps.
            if case .move(let x, let y) = event {
                fast?.move(
                    x: EdgeMoveSender.normalized(x),
                    y: EdgeMoveSender.normalized(y)
                )
                return
            }
            continuation.yield(event)
        }
        do {
            try capture.start()
            self.capture = capture
        } catch {
            fail(error.localizedDescription)
        }
    }

    private func returnLocal(_ reason: String, warp: Bool = true) {
        setOwning(false)
        awaitingLease = false
        pendingEnter = nil
        pressedKeys.removeAll()
        pressedButtons.removeAll()
        showCursor()
        capture?.stop()
        capture = nil
        if warp {
            let bounds = CGDisplayBounds(CGMainDisplayID())
            CGWarpMouseCursorPosition(CGPoint(x: bounds.midX, y: bounds.midY))
        }
        installCapture()
        onNotice?(reason)
        NSLog("meshlink edge returned local: %@", reason)
    }

    func startScreen(display: UInt8? = nil) {
        if let display {
            videoDisplay = display
        }
        restartScreen(quality: 55)
    }

    private func restartScreen(quality: UInt8) {
        guard let sealed, let udp, let mediaKey else { return }
        currentQuality = quality
        mediaOpener = MediaOpener(key: mediaKey)
        frameBuffer.removeAll()
        hasFrameTimestamp = false
        lastFrameAt = Date()
        frameCounter = 0
        frameIntervalTotal = 0
        Task {
            try? await sealed.send(
                try Wire.encode(
                    OutVideoStart(
                        fps: 15,
                        quality: quality,
                        codec: "mjpeg",
                        display: videoDisplay
                    )
                )
            )
        }
        fastMoves?.jump(x: cursorX, y: cursorY)
    }

    func stopScreen() {
        guard let sealed else { return }
        Task {
            try? await sealed.send(try Wire.encode(OutVideoStop()))
        }
        frameBuffer.removeAll()
        hasFrameTimestamp = false
    }

    private func ingestMedia(_ data: Data) {
        guard let mediaOpener, let (header, payload) = try? mediaOpener.open(data),
              header.kind == 0
        else {
            return
        }
        if !hasFrameTimestamp || header.timestampMS != frameTimestamp {
            frameBuffer.removeAll(keepingCapacity: true)
            frameTimestamp = header.timestampMS
            hasFrameTimestamp = true
        }
        frameBuffer.append(payload)
        guard frameBuffer.count < 12_000_000 else {
            frameBuffer.removeAll()
            return
        }
        if header.flags & 2 != 0, let image = NSImage(data: frameBuffer) {
            onFrame?(image)
            frameBuffer.removeAll(keepingCapacity: true)
            let now = Date()
            let interval = now.timeIntervalSince(lastFrameAt)
            lastFrameAt = now
            frameCounter += 1
            frameIntervalTotal += interval
            if frameCounter >= 30 {
                let average = frameIntervalTotal / Double(frameCounter)
                frameCounter = 0
                frameIntervalTotal = 0
                if average > 0.12, currentQuality > 25 {
                    restartScreen(quality: currentQuality - 10)
                } else if average < 0.07, currentQuality < 70 {
                    restartScreen(quality: min(currentQuality + 5, 70))
                }
            }
        }
    }

    func sendFile(_ url: URL) {
        guard let sealed else {
            onFile?("Start edge control first.")
            return
        }
        pendingFile = url
        Task {
            await performSend(url, sealed)
        }
    }

    private func retryPendingFile() {
        guard let pendingFile else { return }
        self.pendingFile = nil
        sendFile(pendingFile)
    }

    private func performSend(_ url: URL, _ sealed: ClientSealedChannel) async {
        guard let data = try? await Task.detached(operation: { try Data(contentsOf: url) }).value else {
            onFile?("Cannot read \(url.lastPathComponent).")
            return
        }
        let digest = SHA256.hash(data: data)
            .map { String(format: "%02x", $0) }
            .joined()
        let transferID = UInt64(Date().timeIntervalSince1970 * 1000)
        let name = url.lastPathComponent
        do {
            try await sealed.send(
                try Wire.encode(
                    OutFileOffer(
                        transferID: transferID,
                        name: name,
                        size: UInt64(data.count),
                        sha256: digest
                    )
                )
            )
            let offset = await acceptOffset(transferID)
            var cursor = Int(offset)
            while cursor < data.count {
                let end = min(cursor + 262_144, data.count)
                try await sealed.send(
                    try Wire.encode(
                        OutFileChunk(
                            transferID: transferID,
                            offset: UInt64(cursor),
                            data: data[cursor ..< end].base64EncodedString()
                        )
                    )
                )
                cursor = end
                onFile?("\(name) \(cursor * 100 / max(data.count, 1))%")
            }
            try await sealed.send(
                try Wire.encode(OutFileDone(transferID: transferID, sha256: digest))
            )
            await waitDone(transferID)
            pendingFile = nil
            onFile?("File sent and checksum verified.")
        } catch {
            onFile?("File send failed: \(error.localizedDescription)")
        }
    }

    private func acceptOffset(_ transferID: UInt64) async -> UInt64 {
        if let offset = pendingAccepts.removeValue(forKey: transferID) {
            return offset
        }
        return await withCheckedContinuation { continuation in
            fileAccepts[transferID] = continuation
        }
    }

    private func waitDone(_ transferID: UInt64) async {
        if pendingDones.remove(transferID) != nil {
            return
        }
        await withCheckedContinuation { continuation in
            fileDones[transferID] = continuation
        }
    }

    func sendClipboard() {
        guard let sealed else {
            onClipboard?("Start edge control first.")
            return
        }
        let pasteboard = NSPasteboard.general
        let text = pasteboard.string(forType: .string) ?? ""
        let png: Data? = {
            if let png = pasteboard.data(forType: .png) {
                return png
            }
            if let tiff = pasteboard.data(forType: .tiff),
               let rep = NSBitmapImageRep(data: tiff) {
                return rep.representation(using: .png, properties: [:])
            }
            return nil
        }()
        let kind: String
        let data: Data
        if !text.isEmpty {
            kind = "text"
            data = Data(text.utf8)
        } else if let png {
            kind = "png"
            data = png
        } else {
            onClipboard?("The Mac clipboard is empty.")
            return
        }
        let payload = data.base64EncodedString()
        Task {
            try? await sealed.send(
                try Wire.encode(OutClipboardData(kind: kind, data: payload))
            )
            onClipboard?("Clipboard sent.")
        }
    }

    func fetchClipboard() {
        guard let sealed else {
            onClipboard?("Start edge control first.")
            return
        }
        Task {
            try? await sealed.send(try Wire.encode(OutClipboardRequest(kind: "any")))
            onClipboard?("Requested the remote clipboard.")
        }
    }

    func sendLayout(_ layout: InLayout) {
        guard let sealed else { return }
        let out = OutLayout(layout)
        Task {
            try? await sealed.send(try Wire.encode(out))
        }
    }

    private func setOwning(_ owns: Bool) {
        guard ownsLease != owns else { return }
        ownsLease = owns
        fastMoves?.setOwning(owns)
        onLease?(owns)
    }

    private func releaseAll(_ sealed: ClientSealedChannel) async throws {
        let position = fastMoves?.cursor() ?? (cursorX, cursorY)
        for usage in pressedKeys {
            try await sealed.send(
                try Wire.encode(OutKey(usage: usage, modifiers: 0, down: false))
            )
        }
        for button in pressedButtons {
            try await sealed.send(
                try Wire.encode(
                    OutButton(
                        button: UInt8(button),
                        down: false,
                        display: UInt32(display),
                        x: position.0,
                        y: position.1
                    )
                )
            )
        }
        pressedKeys.removeAll()
        pressedButtons.removeAll()
    }

    private func normalized(_ value: Double) -> UInt16 {
        UInt16(min(max(value, 0), 1) * 65_535)
    }

    private func ensureCursorHidden() {
        let now = Date()
        guard !cursorHidden || now.timeIntervalSince(lastHide) > 0.25 else { return }
        CGDisplayHideCursor(CGMainDisplayID())
        hideCalls += 1
        lastHide = now
        cursorHidden = true
    }

    private func showCursor() {
        guard cursorHidden else { return }
        for _ in 0 ..< hideCalls {
            CGDisplayShowCursor(CGMainDisplayID())
        }
        hideCalls = 0
        cursorHidden = false
    }

    private func fail(_ message: String) {
        NSLog("meshlink edge failed: %@", message)
        showCursor()
        capture?.stop()
        capture = nil
        fastMoves?.setOwning(false)
        fastMoves = nil
        udp?.stop()
        udp = nil
        continuation?.finish()
        continuation = nil
        eventTask?.cancel()
        eventTask = nil
        if let control {
            Task { await control.close() }
        }
        control = nil
        sealed = nil
        setState(.failed(message))
        let permanent = message.localizedCaseInsensitiveContains("accessibility")
            || message.localizedCaseInsensitiveContains("not paired")
            || message.localizedCaseInsensitiveContains("identity")
        if !stopped, !permanent, retryCount < 3 {
            retryCount += 1
            retryTask?.cancel()
            retryTask = Task { [weak self] in
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                guard !Task.isCancelled, let self, !self.stopped else { return }
                self.start()
            }
        }
    }

    private func setState(_ state: State) {
        self.state = state
        onState?(state)
    }
}
