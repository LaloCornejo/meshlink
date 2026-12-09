import Foundation

/// Wire constants shared with the Rust crates.
public enum MeshlinkProtocol {
    public static let version: UInt16 = 1
    public static let serviceType = "_meshlink._tcp."
    public static let controlPort: UInt16 = 47800
    public static let dataPort: UInt16 = 47801
    public static let inputMagic: UInt16 = 0x4D4C
    public static let inputHeaderLength = 20
}

/// Parsed Bonjour TXT record.
public struct ServiceTxt: Equatable, Sendable {
    public let version: UInt16
    public let deviceID: String
    public let name: String
    public let capabilities: UInt32

    public init(version: UInt16, deviceID: String, name: String, capabilities: UInt32) {
        self.version = version
        self.deviceID = deviceID
        self.name = name
        self.capabilities = capabilities
    }

    public init?(pairs: [(String, String)]) {
        var version: UInt16?
        var deviceID: String?
        var name: String?
        var capabilities: UInt32 = 0
        for (key, value) in pairs {
            switch key {
            case "v": version = UInt16(value)
            case "id": deviceID = value
            case "n": name = value
            case "caps": capabilities = UInt32(value, radix: 16) ?? 0
            default: break
            }
        }
        guard let version, let deviceID, let name else { return nil }
        self.init(version: version, deviceID: deviceID, name: name, capabilities: capabilities)
    }
}

/// A peer found on the local network.
public struct Peer: Equatable, Sendable, Identifiable {
    public let id: String
    public let name: String
    public let host: String
    public let addresses: [String]
    public let port: UInt16
    public let txt: ServiceTxt?

    public init(
        id: String,
        name: String,
        host: String,
        addresses: [String],
        port: UInt16,
        txt: ServiceTxt?
    ) {
        self.id = id
        self.name = name
        self.host = host
        self.addresses = addresses
        self.port = port
        self.txt = txt
    }

    /// Preferred WebSocket URL. LAN addresses win, VPN and loopback lose.
    public var controlURL: URL? {
        let ranked = addresses.sorted { Self.addressScore($0) < Self.addressScore($1) }
        guard let host = ranked.first ?? (host.isEmpty ? nil : host) else { return nil }
        return URL(string: "ws://\(host):\(port)")
    }

    static func addressScore(_ value: String) -> Int {
        if value == "127.0.0.1" || value == "::1" { return 9 }
        let parts = value.split(separator: ".").compactMap { Int($0) }
        if parts.count == 4 {
            if parts[0] == 10 { return 0 }
            if parts[0] == 192 && parts[1] == 168 { return 0 }
            if parts[0] == 172 && (16 ... 31).contains(parts[1]) { return 0 }
            if parts[0] == 169 && parts[1] == 254 { return 6 }
            if parts[0] == 100 && (64 ... 127).contains(parts[1]) { return 8 }
            return 2
        }
        if value.contains(":") {
            return value.lowercased().hasPrefix("fe80") ? 7 : 3
        }
        return 5
    }
}
