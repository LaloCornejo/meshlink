import Foundation
import MeshlinkKit

/// Decoded `meshlink://pair` link from the QR code.
struct QRPayload {
    let host: String
    let port: UInt16
    let targetPort: UInt16
    let code: PairingCode

    static func parse(_ raw: String) -> QRPayload? {
        guard
            let components = URLComponents(string: raw),
            components.scheme == "meshlink",
            let items = components.queryItems
        else {
            return nil
        }
        let map = Dictionary(items.map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { first, _ in first })
        guard
            let host = map["h"], !host.isEmpty,
            let portText = map["p"], let port = UInt16(portText),
            let encoded = map["d"], let bytes = Data(base64URL: encoded),
            let code = PairingCode(bytes: bytes)
        else {
            return nil
        }
        let targetPort = map["tp"].flatMap(UInt16.init) ?? port
        return QRPayload(host: host, port: port, targetPort: targetPort, code: code)
    }

    var webSocketURL: URL? {
        URL(string: "ws://\(host):\(port)")
    }
}

extension Data {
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

extension String {
    var hexBytes: Data {
        var data = Data()
        var index = startIndex
        while index < endIndex {
            let next = self.index(index, offsetBy: 2, limitedBy: endIndex) ?? endIndex
            if let byte = UInt8(self[index ..< next], radix: 16) {
                data.append(byte)
            }
            index = next
        }
        return data
    }
}

extension Data {
    var hexString: String {
        map { String(format: "%02x", $0) }.joined()
    }
}
