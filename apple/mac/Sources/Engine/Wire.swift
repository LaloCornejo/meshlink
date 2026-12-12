import Foundation

enum Wire {
    static let encoder = JSONEncoder()
    static let decoder = JSONDecoder()

    static func encode<T: Encodable>(_ value: T) throws -> String {
        let data = try encoder.encode(value)
        return String(decoding: data, as: UTF8.self)
    }

    static func decode<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        try decoder.decode(type, from: data)
    }

    static func tag(in data: Data) -> String? {
        guard let envelope = try? decoder.decode(WireEnvelope.self, from: data) else {
            return nil
        }
        return envelope.t
    }
}

struct WireEnvelope: Decodable {
    let t: String
}

// MARK: - Session handshake

struct InHello: Decodable {
    let proto: UInt16
    let deviceID: String
    let name: String
    let capabilities: UInt32
    let identity: String?

    enum CodingKeys: String, CodingKey {
        case proto
        case deviceID = "device_id"
        case name
        case capabilities
        case identity
    }
}

struct OutHelloOk: Encodable {
    let t = "hello_ok"
    let proto: UInt16
    let deviceID: String
    let name: String
    let capabilities: UInt32
    let identity: String

    enum CodingKeys: String, CodingKey {
        case t
        case proto
        case deviceID = "device_id"
        case name
        case capabilities
        case identity
    }
}

struct OutAuthChallenge: Encodable {
    let t = "auth_challenge"
    let nonce: String
    let ephemeral: String
}

struct InAuthResponse: Decodable {
    let deviceID: String
    let signature: String
    let ephemeral: String

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
        case signature
        case ephemeral
    }
}

struct OutAuthOk: Encodable {
    let t = "auth_ok"
    let deviceID: String

    enum CodingKeys: String, CodingKey {
        case t
        case deviceID = "device_id"
    }
}

// MARK: - First pairing

struct OutPairBegin: Encodable {
    let t = "pair_begin"
    let deviceID: String
    let identity: String
    let ephemeral: String
    let nonce: String

    enum CodingKeys: String, CodingKey {
        case t
        case deviceID = "device_id"
        case identity
        case ephemeral
        case nonce
    }
}

struct InPairProof: Decodable {
    let identity: String
    let ephemeral: String
    let signature: String
}

struct PairCommit: Codable {
    let t: String
    let sas: String

    init(sas: String) {
        self.t = "pair_commit"
        self.sas = sas
    }
}

struct InPairCommit: Decodable {
    let sas: String
}

// MARK: - Session traffic

struct InPing: Decodable {
    let tsMS: UInt64

    enum CodingKeys: String, CodingKey {
        case tsMS = "ts_ms"
    }
}

struct OutPong: Encodable {
    let t = "pong"
    let tsMS: UInt64

    enum CodingKeys: String, CodingKey {
        case t
        case tsMS = "ts_ms"
    }
}

struct InLeaseRequest: Decodable {
    let lease: UInt64
}

struct OutLeaseGrant: Encodable {
    let t = "lease_grant"
    let lease: UInt64
    let owner: String
    let ttlMS: UInt32

    enum CodingKeys: String, CodingKey {
        case t
        case lease
        case owner
        case ttlMS = "ttl_ms"
    }
}

struct InLeaseRelease: Decodable {
    let lease: UInt64
}

struct OutLeaseRelease: Encodable {
    let t = "lease_release"
    let lease: UInt64
}

struct OutLeaseDenied: Encodable {
    let t = "lease_denied"
    let lease: UInt64
    let owner: String
    let reason: String
}

struct OutLeaseRevoke: Encodable {
    let t = "lease_revoke"
    let lease: UInt64
    let reason: String
}

struct InKey: Decodable {
    let usage: UInt16
    let modifiers: UInt8
    let down: Bool
}

struct InButton: Decodable {
    let button: UInt8
    let down: Bool
    let display: UInt32
    let x: UInt16
    let y: UInt16
}

struct InScroll: Decodable {
    let display: UInt32
    let dx: Int32
    let dy: Int32
}

struct InText: Decodable {
    let text: String
}

struct InClipboardRequest: Decodable {
    let kind: String
}

struct InClipboardData: Decodable {
    let kind: String
    let data: String
}

struct InVideoStart: Decodable {
    let fps: UInt8
    let quality: UInt8
    let codec: String?
    let display: UInt8?
}

struct InVideoStop: Decodable {}

struct OutVideoStart: Encodable {
    let t = "video_start"
    let fps: UInt8
    let quality: UInt8
    let codec: String
    let display: UInt8
}

struct OutVideoStop: Encodable {
    let t = "video_stop"
}

struct OutClipboardRequest: Encodable {
    let t = "clipboard_request"
    let kind: String
}

struct OutClipboardData: Encodable {
    let t = "clipboard_data"
    let kind: String
    let data: String
}

struct OutFileOffer: Encodable {
    let t = "file_offer"
    let transferID: UInt64
    let name: String
    let size: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case t
        case transferID = "transfer_id"
        case name
        case size
        case sha256
    }
}

struct InFileAccept: Decodable {
    let transferID: UInt64
    let offset: UInt64

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case offset
    }
}

struct OutFileChunk: Encodable {
    let t = "file_chunk"
    let transferID: UInt64
    let offset: UInt64
    let data: String

    enum CodingKeys: String, CodingKey {
        case t
        case transferID = "transfer_id"
        case offset
        case data
    }
}

struct InFileOffer: Decodable {
    let transferID: UInt64
    let name: String
    let size: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case name
        case size
        case sha256
    }
}

struct OutFileAccept: Encodable {
    let t = "file_accept"
    let transferID: UInt64
    let offset: UInt64

    enum CodingKeys: String, CodingKey {
        case t
        case transferID = "transfer_id"
        case offset
    }
}

struct InFileChunk: Decodable {
    let transferID: UInt64
    let offset: UInt64
    let data: String

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case offset
        case data
    }
}

struct InFileDone: Decodable {
    let transferID: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case sha256
    }
}

struct OutFileDone: Encodable {
    let t = "file_done"
    let transferID: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case t
        case transferID = "transfer_id"
        case sha256
    }
}

// MARK: - Errors

struct InError: Decodable {
    let code: String
    let message: String
}

struct OutError: Encodable {
    let t = "error"
    let code: String
    let message: String
}

extension Data {
    var base64String: String { base64EncodedString() }
}


// MARK: - Controller side

struct OutClientHello: Encodable {
    let t = "hello"
    let proto: UInt16
    let deviceID: String
    let name: String
    let capabilities: UInt32
    let identity: String

    enum CodingKeys: String, CodingKey {
        case t
        case proto
        case deviceID = "device_id"
        case name
        case capabilities
        case identity
    }
}

struct ClientHelloOk: Decodable {
    let proto: UInt16
    let deviceID: String
    let name: String
    let capabilities: UInt32
    let identity: String?

    enum CodingKeys: String, CodingKey {
        case proto
        case deviceID = "device_id"
        case name
        case capabilities
        case identity
    }
}

struct ClientAuthChallenge: Decodable {
    let nonce: String
    let ephemeral: String
}

struct OutClientAuthResponse: Encodable {
    let t = "auth_response"
    let deviceID: String
    let signature: String
    let ephemeral: String

    enum CodingKeys: String, CodingKey {
        case t
        case deviceID = "device_id"
        case signature
        case ephemeral
    }
}

struct ClientAuthOk: Decodable {
    let deviceID: String

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
    }
}

struct InPairBegin: Decodable {
    let deviceID: String
    let identity: String
    let ephemeral: String
    let nonce: String

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
        case identity
        case ephemeral
        case nonce
    }
}

struct OutPairProof: Encodable {
    let t = "pair_proof"
    let identity: String
    let ephemeral: String
    let signature: String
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


struct OutLeaseRequest: Encodable {
    let t = "lease_request"
    let lease: UInt64
}

struct OutLayoutRequest: Encodable {
    let t = "layout_request"
}

struct SharedPoint: Codable, Equatable {
    let x: Double
    let y: Double
}

struct InLayout: Decodable, Equatable {
    let revision: UInt64
    let macWidth: UInt32
    let macHeight: UInt32
    let positions: [String: SharedPoint]
    let edgeOverride: String

    enum CodingKeys: String, CodingKey {
        case revision
        case macWidth = "mac_width"
        case macHeight = "mac_height"
        case positions
        case edgeOverride = "edge_override"
    }
}

struct OutLayout: Encodable {
    let t = "layout"
    let revision: UInt64
    let macWidth: UInt32
    let macHeight: UInt32
    let positions: [String: SharedPoint]
    let edgeOverride: String

    enum CodingKeys: String, CodingKey {
        case t
        case revision
        case macWidth = "mac_width"
        case macHeight = "mac_height"
        case positions
        case edgeOverride = "edge_override"
    }

    init(_ layout: InLayout) {
        revision = layout.revision
        macWidth = layout.macWidth
        macHeight = layout.macHeight
        positions = layout.positions
        edgeOverride = layout.edgeOverride
    }
}

struct ClientLeaseGrant: Decodable {
    let lease: UInt64
    let owner: String
    let ttlMS: UInt32

    enum CodingKeys: String, CodingKey {
        case lease
        case owner
        case ttlMS = "ttl_ms"
    }
}

struct ClientLeaseDenied: Decodable {
    let lease: UInt64
    let owner: String
    let reason: String
}

struct ClientLeaseRevoke: Decodable {
    let lease: UInt64
    let reason: String
}

struct OutKey: Encodable {
    let t = "key"
    let usage: UInt16
    let modifiers: UInt8
    let down: Bool
}

struct OutButton: Encodable {
    let t = "button"
    let button: UInt8
    let down: Bool
    let display: UInt32
    let x: UInt16
    let y: UInt16
}

struct OutScroll: Encodable {
    let t = "scroll"
    let display: UInt32
    let dx: Int32
    let dy: Int32
}


// MARK: - Displays

struct OutDisplayListRequest: Encodable {
    let t = "display_list_request"
}

struct InDisplayList: Decodable {
    let displays: [TargetDisplay]
}

struct TargetDisplay: Decodable, Equatable, Identifiable {
    let id: UInt32
    let name: String
    let x: Int32
    let y: Int32
    let width: UInt32
    let height: UInt32
    let scale: Float
    let primary: Bool
}
