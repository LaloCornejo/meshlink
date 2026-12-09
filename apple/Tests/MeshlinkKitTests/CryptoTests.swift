import Foundation
import Testing

@testable import MeshlinkKit

struct CryptoTests {
    private let key = Data(repeating: 7, count: 32)

    @Test func sealOpenRoundtrip() throws {
        var sealer = Sealer(key: key, aad: Data("control".utf8))
        var opener = Opener(key: key, aad: Data("control".utf8))
        let packet = try sealer.seal(Data("hello".utf8))
        let plain = try opener.open(packet)
        #expect(plain == Data("hello".utf8))
    }

    @Test func replayRejected() throws {
        var sealer = Sealer(key: key, aad: Data("control".utf8))
        var opener = Opener(key: key, aad: Data("control".utf8))
        let packet = try sealer.seal(Data("hello".utf8))
        _ = try opener.open(packet)
        #expect(throws: MLCryptoError.replay) {
            try opener.open(packet)
        }
    }

    @Test func tamperRejected() throws {
        var sealer = Sealer(key: key, aad: Data("control".utf8))
        var opener = Opener(key: key, aad: Data("control".utf8))
        var packet = try sealer.seal(Data("hello".utf8))
        packet[packet.count - 1] ^= 0xFF
        #expect(throws: MLCryptoError.aead) {
            try opener.open(packet)
        }
    }

    @Test func reorderedInsideWindowAccepted() throws {
        var sealer = Sealer(key: key, aad: Data("control".utf8))
        var opener = Opener(key: key, aad: Data("control".utf8))
        let first = try sealer.seal(Data("one".utf8))
        let second = try sealer.seal(Data("two".utf8))
        #expect(try opener.open(second) == Data("two".utf8))
        #expect(try opener.open(first) == Data("one".utf8))
    }

    @Test func aadSeparatesStreams() throws {
        var sealer = Sealer(key: key, aad: Data("control".utf8))
        var opener = Opener(key: key, aad: Data("input".utf8))
        let packet = try sealer.seal(Data("hello".utf8))
        #expect(throws: MLCryptoError.aead) {
            try opener.open(packet)
        }
    }

    @Test func identitySignsAndVerifies() throws {
        let identity = try Identity(seed: Data(repeating: 9, count: 32))
        let message = Data("transcript".utf8)
        let signature = try identity.sign(message)
        #expect(identity.publicIdentity.verify(message, signature: signature))
        #expect(!identity.publicIdentity.verify(Data("other".utf8), signature: signature))
    }

    @Test func sharedSecretMatches() throws {
        let a = try Identity(seed: Data(repeating: 1, count: 32))
        let b = try Identity(seed: Data(repeating: 2, count: 32))
        let ab = try a.agree(with: b.publicIdentity.agreement)
        let ba = try b.agree(with: a.publicIdentity.agreement)
        #expect(ab == ba)
    }

    @Test func sasIsSixDigits() {
        let session = deriveSession(shared: Data(repeating: 3, count: 32), transcript: Data("transcript".utf8))
        let isDigits = session.sas.allSatisfy { $0.isNumber }
        #expect(session.sas.count == 6)
        #expect(isDigits)
    }
}
