import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import MeshlinkKit
import ServiceManagement
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    @Published var plates: [Plate] = []
    @Published var selectedID: String?
    @Published var nearbyCount = 0
    @Published var localName = Host.current().localizedName ?? "This Mac"
    @Published var fingerprint = "········"
    @Published var accessibility = false
    @Published var screenRecording = false
    @Published var dockGuide: CGRect?
    @Published var draggedID: String?
    @Published var targetState: TargetState = .stopped
    @Published var pairedPeers: [StoredPeer] = []
    @Published var onlinePeers: Set<String> = []
    @Published var pairing: PairingSession?
    @Published var showPairing = false
    @Published var pairComputer: PairComputerSession?
    @Published var showPairComputer = false
    @Published var targets: [TargetRecord] = []
    @Published var edgeState: EdgeClient.State = .idle
    @Published var edgePlateID: String?
    @Published var edgeNotice: String?
    @Published var clipboardNotice: String?
    @Published var fileNotice: String?
    @Published var screenOpen = false
    @Published var screenFrame: NSImage?
    @Published var screenDisplay: UInt8 = 0
    @Published var launchAtLogin = false
    @Published var startupNotice: String?
    @Published var leftSidebarCollapsed = false
    @Published var rightSidebarCollapsed = false

    private let browser = PeerBrowser()
    private let defaultsKey = "mac.layout.v1"
    private var identity: Identity?
    private var target: TargetServer?
    private var edgeClient: EdgeClient?
    private var edgeSuppressed = false
    private var remotePaused = false
    private var remoteLayout: InLayout?
    private var layoutRevision: UInt64 = 0
    private var lastLayoutSignature = ""
    private var menuBar: MenuBarController?

    init() {
        leftSidebarCollapsed = UserDefaults.standard.bool(forKey: "mac.leftSidebarCollapsed")
        rightSidebarCollapsed = UserDefaults.standard.bool(forKey: "mac.rightSidebarCollapsed")
        loadIdentity()
        loadLayout()
        mergeTargets()
        refreshPermissions()
        autoStartEdgeIfNeeded()
        pairedPeers = visiblePeers()
        startTarget()
        startDiscovery()
        configureLaunchAtLogin()
        menuBar = MenuBarController(model: self)
    }

    // MARK: Selection

    var selectedPlate: Plate? {
        guard let selectedID else { return nil }
        return plates.first { $0.id == selectedID }
    }

    func bridge(for id: String) -> Bridge? {
        bridges.first { $0.aID == id || $0.bID == id }
    }

    var bridges: [Bridge] {
        LayoutEngine.bridges(plates)
    }

    func binding(for id: String, keyPath: WritableKeyPath<Plate, Bool>) -> Binding<Bool> {
        Binding(
            get: { [weak self] in
                self?.plates.first { $0.id == id }?[keyPath: keyPath] ?? false
            },
            set: { [weak self] value in
                guard let self, let index = self.plates.firstIndex(where: { $0.id == id }) else { return }
                self.plates[index][keyPath: keyPath] = value
                self.save()
            }
        )
    }

    // MARK: Arrangement

    func beginDrag(_ id: String) {
        draggedID = id
        selectedID = id
    }

    func drag(_ id: String, to point: CGPoint) {
        guard let index = plates.firstIndex(where: { $0.id == id }) else { return }
        let others = plates.filter { $0.id != id }
        if let dock = LayoutEngine.snap(plates[index], proposed: point, others: others) {
            plates[index].x = Double(dock.position.x)
            plates[index].y = Double(dock.position.y)
            dockGuide = dock.guide
        } else {
            plates[index].x = Double(point.x)
            plates[index].y = Double(point.y)
            dockGuide = nil
        }
    }

    func endDrag(_ id: String) {
        draggedID = nil
        dockGuide = nil
        save()
        syncLayout()
        autoStartEdgeIfNeeded()
    }

    func autoArrange() {
        let targets = plates
            .filter { !$0.isLocal && $0.id.hasPrefix("target:") }
            .sorted { $0.x < $1.x }
        var x = 0.0
        var maxBottom = 0.0
        var minX = Double.infinity
        var maxX = -Double.infinity
        for plate in targets {
            guard let index = plates.firstIndex(where: { $0.id == plate.id }) else { continue }
            plates[index].x = x
            plates[index].y = 0
            minX = min(minX, x)
            maxX = max(maxX, x + Double(plates[index].canvasSize.width))
            maxBottom = max(maxBottom, Double(plates[index].canvasSize.height))
            x += Double(plates[index].canvasSize.width)
        }
        if let index = plates.firstIndex(where: \.isLocal) {
            let width = Double(plates[index].canvasSize.width)
            plates[index].x = (minX + maxX) / 2 - width / 2
            plates[index].y = maxBottom
        }
        withAnimation(.spring(response: 0.45, dampingFraction: 0.86)) {
            selectedID = selectedID ?? "local"
        }
        save()
        syncLayout()
    }

    // MARK: Sidebars

    func toggleLeftSidebar() {
        leftSidebarCollapsed.toggle()
        UserDefaults.standard.set(
            leftSidebarCollapsed,
            forKey: "mac.leftSidebarCollapsed"
        )
    }

    func toggleRightSidebar() {
        rightSidebarCollapsed.toggle()
        UserDefaults.standard.set(
            rightSidebarCollapsed,
            forKey: "mac.rightSidebarCollapsed"
        )
    }

    // MARK: Startup

    func refreshLaunchAtLogin() {
        launchAtLogin = SMAppService.mainApp.status == .enabled
    }

    func setLaunchAtLogin(_ enabled: Bool) {
        do {
            if enabled {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
            startupNotice = nil
        } catch {
            startupNotice = error.localizedDescription
        }
        UserDefaults.standard.set(true, forKey: "mac.launchAtLogin.chosen")
        refreshLaunchAtLogin()
    }

    private func configureLaunchAtLogin() {
        if !UserDefaults.standard.bool(forKey: "mac.launchAtLogin.chosen") {
            UserDefaults.standard.set(true, forKey: "mac.launchAtLogin.chosen")
            if SMAppService.mainApp.status == .notRegistered {
                try? SMAppService.mainApp.register()
            }
        }
        refreshLaunchAtLogin()
    }

    // MARK: Permissions

    func refreshPermissions() {
        accessibility = AXIsProcessTrusted()
        screenRecording = CGPreflightScreenCaptureAccess()
        if accessibility {
            autoStartEdgeIfNeeded()
        }
    }

    func requestAccessibility() {
        let options = [
            kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true
        ] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(options)
        refreshPermissions()
    }

    func openAccessibility() {
        open("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
    }

    func openScreenRecording() {
        open("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
    }

    private func open(_ value: String) {
        guard let url = URL(string: value) else { return }
        NSWorkspace.shared.open(url)
    }

    // MARK: Identity

    private func loadIdentity() {
        AppPaths.ensureData()
        let url = AppPaths.data.appendingPathComponent("identity.seed")

        // The Rust daemon paired the current phone. Keep that identity once,
        // so the Swift target does not force a re-pair.
        if !FileManager.default.fileExists(atPath: url.path) {
            let legacy = AppPaths.legacyData.appendingPathComponent("identity.seed")
            if let saved = try? Data(contentsOf: legacy), saved.count == 32 {
                try? saved.write(to: url)
                try? FileManager.default.setAttributes(
                    [.posixPermissions: 0o600],
                    ofItemAtPath: url.path
                )
            }
        }

        let seed: Data
        if let saved = try? Data(contentsOf: url), saved.count == 32 {
            seed = saved
        } else {
            let fresh = Identity.generate()
            seed = fresh.signing.rawRepresentation
            try? seed.write(to: url)
            try? FileManager.default.setAttributes(
                [.posixPermissions: 0o600],
                ofItemAtPath: url.path
            )
        }

        guard let identity = try? Identity(seed: seed) else { return }
        self.identity = identity
        fingerprint = identity.publicIdentity.fingerprint.hex
    }

    // MARK: Discovery

    // MARK: Target

    private func startTarget() {
        guard let identity else { return }
        let server = TargetServer(identity: identity)
        server.onState = { [weak self] state in
            self?.targetState = state
        }
        server.onSessions = { [weak self] ids in
            self?.onlinePeers = ids
        }
        server.onLease = { [weak self] active in
            self?.targetLeaseChanged(active)
        }
        server.start()
        target = server
    }

    func presentPairing() {
        guard let identity else { return }
        if showPairing, pairing != nil { return }
        pairing?.stop()
        pairedPeers = visiblePeers()
        let session = PairingSession(identity: identity)
        session.onPaired = { [weak self] in
            DispatchQueue.main.async {
                self?.pairedPeers = self?.visiblePeers() ?? []
            }
        }
        session.start()
        pairing = session
        showPairing = true
    }

    func presentPairComputer() {
        guard let identity else { return }
        let session = PairComputerSession(identity: identity, localName: localName)
        session.onPaired = { [weak self] in
            self?.loadTargets()
        }
        pairComputer = session
        showPairComputer = true
    }

    func dismissPairComputer() {
        pairComputer?.cancel()
        pairComputer = nil
        showPairComputer = false
        loadTargets()
    }

    func target(for plate: Plate) -> TargetRecord? {
        let prefix = "target:"
        guard plate.id.hasPrefix(prefix) else { return nil }
        let rest = plate.id.dropFirst(prefix.count)
        let deviceID = String(rest.split(separator: ":").first ?? "")
        return targets.first { $0.deviceID == deviceID }
    }

    func edgeSide(for plate: Plate) -> ScreenEdge? {
        guard
            let bridge = bridge(for: plate.id),
            let local = plates.first(where: \.isLocal),
            bridge.aID == local.id || bridge.bID == local.id
        else {
            return nil
        }
        return bridge.edge(for: local.id)
    }

    func startEdge(for plate: Plate) {
        guard !remotePaused else {
            edgeNotice = "The paired computer has the pointer. Press Control-Option-H to reclaim it."
            return
        }
        guard let record = target(for: plate), let identity else { return }
        edgeSuppressed = false
        guard let side = edgeSide(for: plate) else {
            edgeNotice = "Dock this screen against the Mac first."
            return
        }

        stopEdgeClient()
        edgeNotice = nil
        let displayIndex = UInt8(clamping: Int(plate.displayID ?? 0))
        screenDisplay = displayIndex
        let client = EdgeClient(
            target: record,
            identity: identity,
            side: side,
            display: displayIndex
        )
        client.onDisplays = { [weak self] displays in
            self?.applyDisplays(displays, for: record)
        }
        client.onLease = { [weak self] active in
            self?.edgeLeaseChanged(active)
        }
        client.onLayout = { [weak self] layout in
            self?.applyRemoteLayout(layout)
        }
        client.onClipboard = { [weak self] message in
            self?.clipboardNotice = message
        }
        client.onNotice = { [weak self] message in
            self?.edgeNotice = message
        }
        client.onFile = { [weak self] message in
            self?.fileNotice = message
        }
        client.onFrame = { [weak self] image in
            self?.screenFrame = image
        }
        client.onState = { [weak self] state in
            guard let self else { return }
            self.edgeState = state
            switch state {
            case .live:
                self.setPlateOnline(plate.id, true)
                self.edgeNotice = nil
                if self.screenOpen {
                    self.edgeClient?.startScreen()
                }
            case .failed(let message):
                self.setPlateOnline(plate.id, false)
                self.edgeNotice = message
                self.closeScreen()
            case .idle:
                self.setPlateOnline(plate.id, false)
                self.closeScreen()
            case .connecting:
                break
            }
        }
        edgeClient = client
        edgePlateID = plate.id
        client.start()
    }

    func toggleEdge() {
        if edgeClient != nil {
            stopEdge()
            return
        }
        let candidates = plates.filter {
            target(for: $0) != nil && edgeSide(for: $0) != nil
        }
        guard
            let plate = candidates.first(where: { $0.id == selectedID })
                ?? candidates.first
        else {
            return
        }
        startEdge(for: plate)
    }

    func sendClipboard() {
        guard let edgeClient else {
            clipboardNotice = "Start edge control first."
            return
        }
        edgeClient.sendClipboard()
    }

    func openScreen() {
        guard let edgeClient else {
            edgeNotice = "Start edge control first."
            return
        }
        screenOpen = true
        edgeClient.startScreen(display: screenDisplay)
    }

    func selectScreenDisplay(_ display: UInt8) {
        screenDisplay = display
        guard screenOpen else { return }
        edgeClient?.startScreen(display: display)
    }

    var edgeDisplays: [Plate] {
        guard let edgePlateID else { return [] }
        let parts = edgePlateID.split(separator: ":")
        guard parts.count >= 2 else { return [] }
        let prefix = "\(parts[0]):\(parts[1])"
        return plates
            .filter {
                ($0.id == prefix || $0.id.hasPrefix(prefix + ":"))
                    && $0.displayID != nil
            }
            .sorted { $0.x < $1.x }
    }

    func closeScreen() {
        screenOpen = false
        screenFrame = nil
        edgeClient?.stopScreen()
    }

    func sendFile() {
        guard let edgeClient else {
            fileNotice = "Start edge control first."
            return
        }
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.begin { response in
            guard response == .OK, let url = panel.url else { return }
            edgeClient.sendFile(url)
        }
    }

    func fetchClipboard() {
        guard let edgeClient else {
            clipboardNotice = "Start edge control first."
            return
        }
        edgeClient.fetchClipboard()
    }

    func stopEdge() {
        edgeSuppressed = true
        stopEdgeClient()
    }

    private func stopEdgeClient() {
        closeScreen()
        edgeClient?.stop()
        edgeClient = nil
        if let edgePlateID {
            setPlateOnline(edgePlateID, false)
        }
        edgePlateID = nil
        edgeState = .idle
    }

    private func targetLeaseChanged(_ active: Bool) {
        if active {
            remotePaused = true
            edgeNotice = "The paired computer has the pointer. Press Control-Option-H to reclaim it."
            stopEdgeClient()
        } else {
            remotePaused = false
            if edgeNotice?.hasPrefix("The paired computer has the pointer") == true {
                edgeNotice = nil
            }
            autoStartEdgeIfNeeded()
        }
    }

    private func edgeLeaseChanged(_ active: Bool) {
        target?.setOutboundBlocked(active)
    }

    private func autoStartEdgeIfNeeded() {
        guard !edgeSuppressed, !remotePaused, edgeClient == nil, accessibility else { return }
        let candidates = plates.filter {
            target(for: $0) != nil && edgeSide(for: $0) != nil
        }
        guard
            let plate = candidates.first(where: { $0.id == selectedID })
                ?? candidates.first
        else {
            return
        }
        startEdge(for: plate)
    }

    private func setPlateOnline(_ id: String, _ online: Bool) {
        guard let index = plates.firstIndex(where: { $0.id == id }) else { return }
        plates[index].online = online
        save()
    }

    private func loadTargets() {
        targets = TargetStore.load()
        mergeTargets()
        save()
    }

    private func mergeTargets() {
        targets = TargetStore.load()
        for index in plates.indices.reversed() where plates[index].id.hasPrefix("peer:") {
            plates.remove(at: index)
        }
        for target in targets {
            let id = "target:\(target.deviceID)"
            let hasDisplays = plates.contains {
                $0.id == id || $0.id.hasPrefix(id + ":")
            }
            if !hasDisplays {
                let x = (plates.map { $0.frame.maxX }.max() ?? 0) + Double(Layout.gap)
                plates.append(
                    Plate(
                        id: id,
                        name: target.name,
                        platform: .inferred(from: target.name),
                        screenWidth: 1024,
                        screenHeight: 768,
                        x: x,
                        y: 0,
                        online: false,
                        carriesPointer: true,
                        carriesKeyboard: true,
                        address: target.url
                    )
                )
            }
            if let index = plates.firstIndex(where: { $0.id == id }) {
                plates[index].name = target.name
                plates[index].address = target.url
            }
        }
        let names = Set(targets.map(\.name))
        for index in plates.indices.reversed() where plates[index].id.hasPrefix("peer:") {
            // A discovered peer whose target record exists is represented by
            // the target plate instead.
            if names.contains(plates[index].name) {
                plates.remove(at: index)
            }
        }
    }

    private func applyDisplays(_ displays: [TargetDisplay], for target: TargetRecord) {
        guard !displays.isEmpty else { return }
        let targetPrefix = "target:\(target.deviceID)"
        let existing = plates.filter {
            $0.id == targetPrefix || $0.id.hasPrefix(targetPrefix + ":")
        }
        guard let base = existing.first else { return }
        let baseX = base.x
        let baseY = base.y
        let previous = Dictionary(
            uniqueKeysWithValues: existing.compactMap { plate in
                plate.displayID.map { ($0, (x: plate.x, y: plate.y)) }
            }
        )
        let active = edgeState == .live || edgeState == .connecting
        let minX = displays.map(\.x).min() ?? 0
        let firstSelected = selectedID

        plates.removeAll {
            $0.id == targetPrefix || $0.id.hasPrefix(targetPrefix + ":")
        }

        for (index, display) in displays.sorted(by: { $0.x < $1.x }).enumerated() {
            let id = index == 0 ? targetPrefix : "\(targetPrefix):\(index)"
            let saved = previous[display.id]
            let x = saved?.x ?? (baseX + Double(display.x - minX) * Double(Layout.scale))
            let y = saved?.y ?? baseY
            plates.append(
                Plate(
                    id: id,
                    name: displays.count > 1
                        ? "\(target.name) · \(display.name)"
                        : target.name,
                    platform: .inferred(from: target.name),
                    screenWidth: Int(display.width),
                    screenHeight: Int(display.height),
                    x: x,
                    y: y,
                    online: active,
                    carriesPointer: true,
                    carriesKeyboard: true,
                    address: target.url,
                    displayID: display.id
                )
            )
        }
        if let firstSelected,
           !plates.contains(where: { $0.id == firstSelected }) {
            selectedID = targetPrefix
        }
        if let remoteLayout {
            applyPositions(remoteLayout)
        }
        save()
    }

    private func applyRemoteLayout(_ layout: InLayout) {
        let accepted = layout.revision > layoutRevision
            || (layout.revision == 0 && layoutRevision == 0)
        guard accepted else {
            if layoutRevision > layout.revision {
                syncLayout()
            }
            return
        }
        remoteLayout = layout
        layoutRevision = layout.revision
        applyPositions(layout)
        save()
    }

    private func applyPositions(_ layout: InLayout) {
        for (key, point) in layout.positions {
            if key == "mac:\(fingerprint)",
               let index = plates.firstIndex(where: \.isLocal)
            {
                plates[index].x = point.x
                plates[index].y = point.y
            } else if key.hasPrefix("screen:"),
                      let displayID = UInt32(key.dropFirst("screen:".count)),
                      let index = plates.firstIndex(where: { $0.displayID == displayID })
            {
                plates[index].x = point.x
                plates[index].y = point.y
            }
        }
    }

    private func syncLayout() {
        guard let local = plates.first(where: \.isLocal), fingerprint != "········" else { return }
        var positions: [String: SharedPoint] = [
            "mac:\(fingerprint)": SharedPoint(x: local.x, y: local.y)
        ]
        for plate in plates where plate.id.hasPrefix("target:") {
            if let displayID = plate.displayID {
                positions["screen:\(displayID)"] = SharedPoint(x: plate.x, y: plate.y)
            }
        }
        let body = positions
            .sorted { $0.key < $1.key }
            .map { "\($0.key)=\($0.value.x),\($0.value.y)" }
            .joined(separator: ";")
        let signature = "\(local.screenWidth)x\(local.screenHeight)|\(body)"
        guard signature != lastLayoutSignature else { return }
        lastLayoutSignature = signature
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        layoutRevision = max(layoutRevision, now)
        remoteLayout = nil
        let layout = InLayout(
            revision: now,
            macWidth: UInt32(max(local.screenWidth, 320)),
            macHeight: UInt32(max(local.screenHeight, 240)),
            positions: positions,
            edgeOverride: "auto"
        )
        edgeClient?.sendLayout(layout)
    }

    private func targetNames() -> Set<String> {
        Set(TargetStore.load().map(\.name))
    }

    func dismissPairing() {
        pairing?.stop()
        pairing = nil
        showPairing = false
        pairedPeers = visiblePeers()
    }

    private func visiblePeers() -> [StoredPeer] {
        PeerStore.load().filter { !$0.name.lowercased().contains("probe") }
    }

    private func startDiscovery() {
        browser.onChange = { [weak self] peers in
            Task { @MainActor [weak self] in
                self?.merge(peers: peers)
            }
        }
        browser.start()
    }

    private func merge(peers: [Peer]) {
        let localAddresses = LocalAddresses.v4()
        let pairedNames = targetNames()
        let targets = TargetStore.load()
        let targetIDs = Set(targets.map(\.deviceID))
        let targetHosts = Set(targets.compactMap { URL(string: $0.url)?.host })
        let visible = peers.filter { peer in
            if let deviceID = peer.txt?.deviceID, targetIDs.contains(deviceID) {
                return false
            }
            if peer.addresses.contains(where: targetHosts.contains) {
                return false
            }
            return !pairedNames.contains(peer.name)
                && !peer.addresses.contains {
                    localAddresses.contains($0) || $0 == "127.0.0.1" || $0 == "::1"
                }
        }
        nearbyCount = visible.count

        // Discovered peers are pairing candidates, not screens. The paired
        // target already supplies its own monitor plates.
        if plates.contains(where: { $0.id.hasPrefix("peer:") }) {
            plates.removeAll { $0.id.hasPrefix("peer:") }
            save()
        }
    }

    // MARK: Layout storage

    private func loadLayout() {
        if
            let data = UserDefaults.standard.data(forKey: defaultsKey),
            let saved = try? JSONDecoder().decode([Plate].self, from: data),
            !saved.isEmpty
        {
            plates = saved
        } else {
            plates = [localPlate()]
        }

        let screen = NSScreen.main?.frame ?? CGRect(x: 0, y: 0, width: 1512, height: 982)
        if let index = plates.firstIndex(where: \.isLocal) {
            plates[index].name = localName
            plates[index].screenWidth = Int(screen.width.rounded())
            plates[index].screenHeight = Int(screen.height.rounded())
            plates[index].online = true
        } else {
            plates.insert(localPlate(), at: 0)
        }

        if selectedID == nil {
            selectedID = plates.first(where: \.isLocal)?.id
        }
    }

    private func localPlate() -> Plate {
        let screen = NSScreen.main?.frame ?? CGRect(x: 0, y: 0, width: 1512, height: 982)
        return Plate(
            id: "local",
            name: localName,
            platform: .mac,
            screenWidth: Int(screen.width.rounded()),
            screenHeight: Int(screen.height.rounded()),
            x: 0,
            y: 0,
            online: true,
            carriesPointer: true,
            carriesKeyboard: true,
            address: nil
        )
    }

    func save() {
        guard let data = try? JSONEncoder().encode(plates) else { return }
        UserDefaults.standard.set(data, forKey: defaultsKey)
    }
}

enum LocalAddresses {
    static func v4() -> Set<String> {
        var result = Set<String>()
        var head: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&head) == 0, let first = head else { return result }
        defer { freeifaddrs(head) }

        var pointer: UnsafeMutablePointer<ifaddrs>? = first
        while let interface = pointer?.pointee {
            defer { pointer = interface.ifa_next }
            guard let address = interface.ifa_addr else { continue }
            guard address.pointee.sa_family == UInt8(AF_INET) else { continue }

            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            let length = socklen_t(address.pointee.sa_len)
            guard getnameinfo(address, length, &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 else {
                continue
            }
            result.insert(String(cString: host))
        }
        return result
    }
}
