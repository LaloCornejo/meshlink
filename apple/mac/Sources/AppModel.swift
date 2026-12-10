import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import MeshlinkKit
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

    private let browser = PeerBrowser()
    private let defaultsKey = "mac.layout.v1"
    private var identity: Identity?

    init() {
        loadIdentity()
        loadLayout()
        refreshPermissions()
        startDiscovery()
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
    }

    func autoArrange() {
        let ordered = plates.sorted { a, b in
            if a.isLocal != b.isLocal { return a.isLocal }
            return a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending
        }
        var x = 0.0
        for plate in ordered {
            guard let index = plates.firstIndex(where: { $0.id == plate.id }) else { continue }
            plates[index].x = x
            plates[index].y = 0
            x += Double(plates[index].canvasSize.width) + Double(Layout.gap)
        }
        withAnimation(.spring(response: 0.45, dampingFraction: 0.86)) {
            selectedID = selectedID ?? "local"
        }
        save()
    }

    // MARK: Permissions

    func refreshPermissions() {
        accessibility = AXIsProcessTrusted()
        screenRecording = CGPreflightScreenCaptureAccess()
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
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let directory = support.appendingPathComponent("meshlink-mac", isDirectory: true)
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let url = directory.appendingPathComponent("identity.seed")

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
        let visible = peers.filter { peer in
            !peer.addresses.contains { localAddresses.contains($0) || $0 == "127.0.0.1" || $0 == "::1" }
        }
        nearbyCount = visible.count

        var nextX = (plates.map { $0.frame.maxX }.max() ?? 0) + Double(Layout.gap)
        for peer in visible {
            let id = "peer:\(peer.name)"
            if let index = plates.firstIndex(where: { $0.id == id }) {
                plates[index].online = true
                if let address = peer.controlURL?.absoluteString {
                    plates[index].address = address
                }
            } else {
                let plate = Plate(
                    id: id,
                    name: peer.name,
                    platform: .inferred(from: peer.name),
                    screenWidth: 1600,
                    screenHeight: 1000,
                    x: nextX,
                    y: 0,
                    online: true,
                    carriesPointer: true,
                    carriesKeyboard: true,
                    address: peer.controlURL?.absoluteString
                )
                nextX += Double(plate.canvasSize.width) + Double(Layout.gap)
                plates.append(plate)
            }
        }

        let seen = Set(visible.map { "peer:\($0.name)" })
        var changed = false
        for index in plates.indices where plates[index].id.hasPrefix("peer:") {
            let online = seen.contains(plates[index].id)
            if plates[index].online != online {
                plates[index].online = online
                changed = true
            }
        }
        if changed { save() }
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
