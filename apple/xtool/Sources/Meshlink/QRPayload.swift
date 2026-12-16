import Foundation
import MeshlinkKit

/// Decoded `meshlink://pair` link from the QR code.
struct QRPayload {
    let host: String
    let port: UInt16
    let targetPort: UInt16
    let code: PairingCode

    static func parse(_ raw: String) -> QRPayload? {
        guard let link = PairingLink(raw: raw) else { return nil }
        return QRPayload(
            host: link.host,
            port: link.port,
            targetPort: link.targetPort,
            code: link.code
        )
    }

    var webSocketURL: URL? {
        URL(string: "ws://\(host):\(port)")
    }
}

extension Data {
    var hexString: String {
        map { String(format: "%02x", $0) }.joined()
    }
}
