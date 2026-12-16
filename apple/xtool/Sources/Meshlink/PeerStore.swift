import Foundation

/// A device this phone has paired with.
struct PeerRecord: Codable, Identifiable, Equatable, Hashable {
    var id: String { deviceID }

    let deviceID: String
    let name: String
    let signing: Data
    let agreement: Data
    let host: String
    let port: UInt16
    let pairedAt: Date

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
        case name
        case signing
        case agreement
        case host
        case port
        case pairedAt = "paired_at"
    }
}

/// Public keys and names live in UserDefaults. They are not secrets.
enum PeerStore {
    private static let key = "meshlink.paired.v1"

    static func load() -> [PeerRecord] {
        guard let data = UserDefaults.standard.data(forKey: key) else { return [] }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return (try? decoder.decode([PeerRecord].self, from: data)) ?? []
    }

    static func save(_ peers: [PeerRecord]) {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        guard let data = try? encoder.encode(peers) else { return }
        UserDefaults.standard.set(data, forKey: key)
    }

    static func add(_ peer: PeerRecord) {
        var peers = load()
        peers.removeAll { $0.deviceID == peer.deviceID }
        peers.append(peer)
        save(peers)
    }

    static func remove(_ peer: PeerRecord) {
        save(load().filter { $0.deviceID != peer.deviceID })
    }
}
