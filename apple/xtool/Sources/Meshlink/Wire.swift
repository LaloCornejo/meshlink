import Foundation

/// Outgoing and incoming control messages for `meshlink/1`.
///
/// The Rust side tags every object with `t`. Swift decodes the payload structs
/// directly, because unknown keys are ignored.

struct Hello: Encodable {
    let t = "hello"
    let proto: UInt16
    let deviceID: String
    let name: String
    let capabilities: UInt32
    let identity: String?

    enum CodingKeys: String, CodingKey {
        case t
        case proto
        case deviceID = "device_id"
        case name
        case capabilities
        case identity
    }
}

struct HelloOk: Decodable {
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

struct PairBegin: Decodable {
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

struct PairProof: Encodable {
    let t = "pair_proof"
    let identity: String
    let ephemeral: String
    let signature: String

    enum CodingKeys: String, CodingKey {
        case t
        case identity
        case ephemeral
        case signature
    }
}

struct PairCommit: Encodable {
    let t = "pair_commit"
    let sas: String

    enum CodingKeys: String, CodingKey {
        case t
        case sas
    }
}

/// The target's reply to a commit. The envelope tag is checked separately.
struct PairCommitReply: Decodable {
    let sas: String
}

struct AuthChallenge: Decodable {
    let nonce: String
    let ephemeral: String
}

struct AuthResponse: Encodable {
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

struct AuthOk: Decodable {
    let deviceID: String

    enum CodingKeys: String, CodingKey {
        case deviceID = "device_id"
    }
}

struct PingOut: Encodable {
    let t = "ping"
    let tsMS: UInt64

    enum CodingKeys: String, CodingKey {
        case t
        case tsMS = "ts_ms"
    }
}

struct PongIn: Decodable {
    let tsMS: UInt64

    enum CodingKeys: String, CodingKey {
        case tsMS = "ts_ms"
    }
}

struct WireError: Decodable {
    let code: String
    let message: String
}

struct Envelope: Decodable {
    let t: String
}

struct LeaseRequestOut: Encodable {
    let t = "lease_request"
    let lease: UInt64
}

struct LeaseReleaseOut: Encodable {
    let t = "lease_release"
    let lease: UInt64
}

struct VideoStartOut: Encodable {
    let t = "video_start"
    let fps: UInt8
    let quality: UInt8
    let codec: String
    let display: UInt8
}

struct VideoStopOut: Encodable {
    let t = "video_stop"
}

struct LeaseGrantIn: Decodable {
    let lease: UInt64
    let owner: String
    let ttlMS: UInt32

    enum CodingKeys: String, CodingKey {
        case lease
        case owner
        case ttlMS = "ttl_ms"
    }
}

struct LeaseDeniedIn: Decodable {
    let lease: UInt64
    let owner: String
    let reason: String
}

struct LeaseRevokeIn: Decodable {
    let lease: UInt64
    let reason: String
}

enum WireCodec {
    static let encoder = JSONEncoder()
    static let decoder = JSONDecoder()

    static func encode<T: Encodable>(_ value: T) throws -> String {
        let data = try encoder.encode(value)
        return String(decoding: data, as: UTF8.self)
    }

    /// Decode a payload, converting a remote `error` frame into a thrown error.
    static func decode<T: Decodable>(_ type: T.Type, from text: String) throws -> T {
        let data = Data(text.utf8)
        if let envelope = try? decoder.decode(Envelope.self, from: data), envelope.t == "error" {
            let error = try decoder.decode(WireError.self, from: data)
            throw PairingError.remote(error.message)
        }
        return try decoder.decode(type, from: data)
    }
}

enum PairingError: LocalizedError {
    case badLink
    case badIdentity
    case fingerprint
    case nonce
    case sas
    case remote(String)
    case notReady
    case cancelled

    var errorDescription: String? {
        switch self {
        case .badLink:
            return "This is not a valid pairing link."
        case .badIdentity:
            return "The target sent an invalid identity."
        case .fingerprint:
            return "The scanned key does not match the target."
        case .nonce:
            return "The pairing code expired or was replayed."
        case .sas:
            return "The codes did not match. Pairing stopped."
        case .remote(let message):
            return message
        case .notReady:
            return "The pairing is not ready yet."
        case .cancelled:
            return "Pairing cancelled."
        }
    }
}


struct KeyEventOut: Encodable {
    let t = "key"
    let usage: UInt16
    let modifiers: UInt8
    let down: Bool

    enum CodingKeys: String, CodingKey {
        case t
        case usage
        case modifiers
        case down
    }
}

struct ButtonEventOut: Encodable {
    let t = "button"
    let button: UInt8
    let down: Bool
    let display: UInt32
    let x: UInt16
    let y: UInt16

    enum CodingKeys: String, CodingKey {
        case t
        case button
        case down
        case display
        case x
        case y
    }
}

struct ScrollEventOut: Encodable {
    let t = "scroll"
    let display: UInt32
    let dx: Int32
    let dy: Int32

    enum CodingKeys: String, CodingKey {
        case t
        case display
        case dx
        case dy
    }
}

struct TextEventOut: Encodable {
    let t = "text"
    let text: String

    enum CodingKeys: String, CodingKey {
        case t
        case text
    }
}


struct ClipboardDataOut: Encodable {
    let t = "clipboard_data"
    let kind: String
    let data: String

    enum CodingKeys: String, CodingKey {
        case t
        case kind
        case data
    }
}

struct ClipboardRequestOut: Encodable {
    let t = "clipboard_request"
    let kind: String

    enum CodingKeys: String, CodingKey {
        case t
        case kind
    }
}

struct ClipboardDataIn: Decodable {
    let kind: String
    let data: String
}

struct FileOfferOut: Encodable {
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

struct FileAcceptIn: Decodable {
    let transferID: UInt64
    let offset: UInt64

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case offset
    }
}

struct FileChunkOut: Encodable {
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

struct FileDoneOut: Encodable {
    let t = "file_done"
    let transferID: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case t
        case transferID = "transfer_id"
        case sha256
    }
}

struct FileDoneIn: Decodable {
    let transferID: UInt64
    let sha256: String

    enum CodingKeys: String, CodingKey {
        case transferID = "transfer_id"
        case sha256
    }
}
