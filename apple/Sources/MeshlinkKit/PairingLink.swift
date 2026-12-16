import Foundation

/// Parsed `meshlink://pair` link.
public struct PairingLink: Equatable, Sendable {
    public let host: String
    public let port: UInt16
    public let targetPort: UInt16
    public let code: PairingCode

    public init?(raw: String) {
        guard
            let components = URLComponents(string: raw),
            components.scheme == "meshlink"
        else {
            return nil
        }
        let items = components.queryItems ?? []
        let map = Dictionary(
            items.map { ($0.name, $0.value ?? "") },
            uniquingKeysWith: { first, _ in first }
        )
        guard
            let host = map["h"], !host.isEmpty,
            let portText = map["p"], let port = UInt16(portText),
            let encoded = map["d"], let bytes = Data(base64URL: encoded),
            let code = PairingCode(bytes: bytes)
        else {
            return nil
        }
        self.host = host
        self.port = port
        self.targetPort = map["tp"].flatMap(UInt16.init) ?? port
        self.code = code
    }

    public var webSocketURL: URL? {
        URL(string: "ws://\(host):\(port)")
    }
}

public extension Data {
    init?(base64URL value: String) {
        var text = value
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        while text.count % 4 != 0 {
            text.append("=")
        }
        self.init(base64Encoded: text)
    }
}
