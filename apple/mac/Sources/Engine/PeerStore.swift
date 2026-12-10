import Foundation

enum AppPaths {
    static var support: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    }

    static var data: URL {
        support.appendingPathComponent("meshlink-mac", isDirectory: true)
    }

    static var legacyData: URL {
        support.appendingPathComponent("com.meshlink.meshlink", isDirectory: true)
    }

    static func ensureData() {
        try? FileManager.default.createDirectory(at: data, withIntermediateDirectories: true)
    }
}

/// A controller this Mac trusts. Mirrors `StoredPeer` in the Rust daemon.
struct StoredPeer: Codable, Identifiable, Equatable {
    var deviceID: String
    var name: String
    var signing: Data
    var agreement: Data
    var pairedAt: UInt64

    var id: String { deviceID }

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
        case name
        case signing
        case agreement
        case pairedAt = "paired_at"
    }
}

private struct PeerFile: Codable {
    var peers: [StoredPeer]
}

enum PeerStore {
    static var fileURL: URL {
        AppPaths.data.appendingPathComponent("peers.json")
    }

    static func load() -> [StoredPeer] {
        AppPaths.ensureData()

        if
            let data = try? Data(contentsOf: fileURL),
            let file = try? JSONDecoder().decode(PeerFile.self, from: data)
        {
            return file.peers
        }

        // The Rust daemon owned the store until the Swift engine landed.
        let legacy = AppPaths.legacyData.appendingPathComponent("peers.json")
        if
            let data = try? Data(contentsOf: legacy),
            let file = try? JSONDecoder().decode(PeerFile.self, from: data)
        {
            save(file.peers)
            return file.peers
        }

        return []
    }

    static func save(_ peers: [StoredPeer]) {
        AppPaths.ensureData()
        let file = PeerFile(peers: peers)
        guard let data = try? JSONEncoder().encode(file) else { return }
        try? data.write(to: fileURL)
        try? FileManager.default.setAttributes(
            [.posixPermissions: 0o600],
            ofItemAtPath: fileURL.path
        )
    }

    @discardableResult
    static func upsert(_ peer: StoredPeer) -> [StoredPeer] {
        var peers = load()
        if let index = peers.firstIndex(where: { $0.deviceID == peer.deviceID }) {
            peers[index] = peer
        } else {
            peers.append(peer)
        }
        save(peers)
        return peers
    }
}
