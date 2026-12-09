import Foundation
import Testing

@testable import MeshlinkKit

struct ProtocolTests {
    @Test func txtRoundtrip() throws {
        let txt = ServiceTxt(
            version: 1,
            deviceID: "a1b2c3d4",
            name: "Mac Studio",
            capabilities: 0xB
        )
        let pairs = [
            ("v", "1"),
            ("id", "a1b2c3d4"),
            ("n", "Mac Studio"),
            ("caps", "b"),
        ]
        #expect(ServiceTxt(pairs: pairs) == txt)
    }

    @Test func controlURLPrefersIPv4() {
        let peer = Peer(
            id: "x",
            name: "Mac",
            host: "meshlink.local.",
            addresses: ["100.105.192.59", "fe80::1", "192.168.1.20", "127.0.0.1"],
            port: 47800,
            txt: nil
        )
        #expect(peer.controlURL?.absoluteString == "ws://192.168.1.20:47800")
    }

    @Test func publicAddressBeatsCGNAT() {
        let peer = Peer(
            id: "x",
            name: "PC",
            host: "",
            addresses: ["100.105.192.59", "203.0.113.9"],
            port: 47800,
            txt: nil
        )
        #expect(peer.controlURL?.absoluteString == "ws://203.0.113.9:47800")
    }
}
