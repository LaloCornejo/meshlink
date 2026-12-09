import CryptoKit
import Foundation

/// Long-term device identity. The seed belongs in the Keychain.
public struct Identity {
    public let signing: Curve25519.Signing.PrivateKey
    public let agreement: Curve25519.KeyAgreement.PrivateKey

    public init(seed: Data) throws {
        let agreementSeed = Data(SHA256.hash(data: Data("meshlink/agreement/v1".utf8) + seed))
        self.signing = try Curve25519.Signing.PrivateKey(rawRepresentation: seed)
        self.agreement = try Curve25519.KeyAgreement.PrivateKey(rawRepresentation: agreementSeed)
    }

    public static func generate() -> Identity {
        // Force-unwrap is safe: a fresh 32-byte key always parses.
        try! Identity(seed: Data((0 ..< 32).map { _ in UInt8.random(in: 0 ... 255) }))
    }

    public var publicIdentity: PublicIdentity {
        PublicIdentity(
            signing: signing.publicKey.rawRepresentation,
            agreement: agreement.publicKey.rawRepresentation
        )
    }

    public func sign(_ message: Data) throws -> Data {
        try signing.signature(for: message)
    }

    public func agree(with peer: Data) throws -> Data {
        let key = try Curve25519.KeyAgreement.PublicKey(rawRepresentation: peer)
        return try agreement.sharedSecretFromKeyAgreement(with: key).withUnsafeBytes { Data($0) }
    }
}

public struct PublicIdentity: Equatable, Sendable {
    public let signing: Data
    public let agreement: Data

    public init(signing: Data, agreement: Data) {
        self.signing = signing
        self.agreement = agreement
    }

    /// `signing || agreement`, 64 bytes.
    public var bytes: Data {
        signing + agreement
    }

    public init?(bytes: Data) {
        guard bytes.count == 64 else { return nil }
        self.signing = bytes[0 ..< 32]
        self.agreement = bytes[32 ..< 64]
    }

    public func verify(_ message: Data, signature: Data) -> Bool {
        guard let key = try? Curve25519.Signing.PublicKey(rawRepresentation: signing) else {
            return false
        }
        return key.isValidSignature(signature, for: message)
    }

    /// Eight-byte fingerprint encoded in the pairing cloud.
    public var fingerprint: Data {
        var data = Data("meshlink/fingerprint/v1".utf8)
        data.append(signing)
        return Data(SHA256.hash(data: data).prefix(8))
    }
}

/// Directional session keys.
public struct SessionKeys: Sendable {
    public let controlClientToServer: Data
    public let controlServerToClient: Data
    public let inputClientToServer: Data
    public let inputServerToClient: Data
    public let mediaServerToClient: Data
    public let sas: String
}

public func deriveSession(shared: Data, transcript: Data) -> SessionKeys {
    let salt = Data(SHA256.hash(data: transcript))
    let sasBytes = expand(shared: shared, salt: salt, info: Data("meshlink/v1/sas".utf8))
    let value = sasBytes.withUnsafeBytes { $0.loadUnaligned(as: UInt64.self) } % 1_000_000
    return SessionKeys(
        controlClientToServer: expand(shared: shared, salt: salt, info: Data("meshlink/v1/control/c2s".utf8)),
        controlServerToClient: expand(shared: shared, salt: salt, info: Data("meshlink/v1/control/s2c".utf8)),
        inputClientToServer: expand(shared: shared, salt: salt, info: Data("meshlink/v1/input/c2s".utf8)),
        inputServerToClient: expand(shared: shared, salt: salt, info: Data("meshlink/v1/input/s2c".utf8)),
        mediaServerToClient: expand(shared: shared, salt: salt, info: Data("meshlink/v1/media/s2c".utf8)),
        sas: String(format: "%06llu", value)
    )
}

private func expand(shared: Data, salt: Data, info: Data) -> Data {
    let key = HKDF<SHA256>.deriveKey(
        inputKeyMaterial: SymmetricKey(data: shared),
        salt: salt,
        info: info,
        outputByteCount: 32
    )
    return key.withUnsafeBytes { Data($0) }
}

public enum MLCryptoError: Error, Equatable {
    case aead
    case shortPacket
    case replay
    case tooOld
}

/// Encrypts one direction with a counter nonce.
public struct Sealer {
    private let key: SymmetricKey
    private let aad: Data
    private var counter: UInt64 = 0

    public init(key: Data, aad: Data) {
        self.key = SymmetricKey(data: key)
        self.aad = aad
    }

    public mutating func seal(_ plaintext: Data) throws -> Data {
        counter += 1
        let nonceData = Self.nonce(counter)
        let nonce = try ChaChaPoly.Nonce(data: nonceData)
        let box: ChaChaPoly.SealedBox
        do {
            box = try ChaChaPoly.seal(plaintext, using: key, nonce: nonce, authenticating: aad)
        } catch {
            throw MLCryptoError.aead
        }
        var out = Data(counter.littleEndianBytes)
        out.append(box.ciphertext)
        out.append(box.tag)
        return out
    }

    static func nonce(_ counter: UInt64) -> Data {
        var bytes = [UInt8](repeating: 0, count: 12)
        withUnsafeBytes(of: counter.littleEndian) { raw in
            for index in 0 ..< 8 {
                bytes[4 + index] = raw[index]
            }
        }
        return Data(bytes)
    }
}

/// Decrypts one direction and rejects replays.
public struct Opener {
    private let key: SymmetricKey
    private let aad: Data
    private var maxSequence: UInt64 = 0
    private var window: UInt64 = 0

    public init(key: Data, aad: Data) {
        self.key = SymmetricKey(data: key)
        self.aad = aad
    }

    public mutating func open(_ packet: Data) throws -> Data {
        guard packet.count >= 8 + 16 else { throw MLCryptoError.shortPacket }
        let sequence = packet.prefix(8).withUnsafeBytes { $0.loadUnaligned(as: UInt64.self) }
        guard sequence != 0 else { throw MLCryptoError.replay }
        let next = try advance(sequence)
        let nonce = try ChaChaPoly.Nonce(data: Sealer.nonce(sequence))
        let body = packet.dropFirst(8)
        let ciphertext = body.dropLast(16)
        let tag = body.suffix(16)
        let box: ChaChaPoly.SealedBox
        do {
            box = try ChaChaPoly.SealedBox(nonce: nonce, ciphertext: ciphertext, tag: tag)
        } catch {
            throw MLCryptoError.aead
        }
        let plaintext: Data
        do {
            plaintext = try ChaChaPoly.open(box, using: key, authenticating: aad)
        } catch {
            throw MLCryptoError.aead
        }
        maxSequence = next.0
        window = next.1
        return plaintext
    }

    private func advance(_ sequence: UInt64) throws -> (UInt64, UInt64) {
        if sequence > maxSequence {
            let shift = sequence - maxSequence
            let shifted = shift >= 64 ? 0 : window << shift
            return (sequence, shifted | 1)
        }
        let delta = maxSequence - sequence
        guard delta < 64 else { throw MLCryptoError.tooOld }
        guard window & (1 << delta) == 0 else { throw MLCryptoError.replay }
        return (maxSequence, window | (1 << delta))
    }
}

private extension UInt64 {
    var littleEndianBytes: [UInt8] {
        withUnsafeBytes(of: littleEndian) { Array($0) }
    }
}

// MARK: - Session handshake

/// One side of an ephemeral X25519 exchange.
public struct EphemeralKey {
    private let key: Curve25519.KeyAgreement.PrivateKey

    public init() {
        self.key = Curve25519.KeyAgreement.PrivateKey()
    }

    public var publicKey: Data {
        key.publicKey.rawRepresentation
    }

    public func agree(with peer: Data) throws -> Data {
        let publicKey = try Curve25519.KeyAgreement.PublicKey(rawRepresentation: peer)
        return try key.sharedSecretFromKeyAgreement(with: publicKey).withUnsafeBytes { Data($0) }
    }
}

/// Canonical bytes the controller signs during the first pair.
public func pairTranscript(
    controllerID: String,
    targetID: String,
    nonce: Data,
    controllerSigning: Data,
    targetSigning: Data,
    controllerEphemeral: Data,
    targetEphemeral: Data
) -> Data {
    var out = Data("meshlink/pair/v1".utf8)
    pushField(&out, Data(controllerID.utf8))
    pushField(&out, Data(targetID.utf8))
    pushField(&out, nonce)
    pushField(&out, controllerSigning)
    pushField(&out, targetSigning)
    pushField(&out, controllerEphemeral)
    pushField(&out, targetEphemeral)
    return out
}

/// Canonical bytes the controller signs on reconnect.
public func authTranscript(
    controllerID: String,
    targetID: String,
    challenge: Data,
    controllerEphemeral: Data,
    targetEphemeral: Data
) -> Data {
    var out = Data("meshlink/auth/v1".utf8)
    pushField(&out, Data(controllerID.utf8))
    pushField(&out, Data(targetID.utf8))
    pushField(&out, challenge)
    pushField(&out, controllerEphemeral)
    pushField(&out, targetEphemeral)
    return out
}

private func pushField(_ out: inout Data, _ value: Data) {
    var length = UInt32(value.count).littleEndian
    withUnsafeBytes(of: &length) { out.append(contentsOf: $0) }
    out.append(value)
}
