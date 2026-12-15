import XCTest
@testable import MeshlinkKit

final class ReedSolomonTests: XCTestCase {
    func testEncodeDecodeWithoutErrors() throws {
        let data = (0 ..< 13).map { UInt8(($0 * 17 + 3) & 0xFF) }
        let codeword = ReedSolomon.encode(data)
        XCTAssertEqual(codeword.count, 23)
        XCTAssertEqual(ReedSolomon.decode(codeword), data)
    }

    func testCorrectsUpToFourByteErrors() throws {
        let data = (0 ..< 13).map { UInt8(($0 * 29 + 11) & 0xFF) }
        let codeword = ReedSolomon.encode(data)
        let patterns: [[(Int, UInt8)]] = [
            [(0, 0x55)],
            [(3, 0x01), (19, 0x80)],
            [(1, 0x10), (7, 0x22), (22, 0xFF)],
            [(0, 0x0F), (5, 0x33), (14, 0xAA), (21, 0x77)],
            [(1, 0x01), (4, 0x02), (9, 0x04), (15, 0x08), (22, 0x10)],
        ]
        for pattern in patterns {
            var damaged = codeword
            for (position, value) in pattern {
                damaged[position] ^= value
            }
            XCTAssertEqual(ReedSolomon.decode(damaged), data, "pattern \(pattern)")
        }
    }

    func testRejectsSixErrors() throws {
        let data = (0 ..< 13).map { UInt8(($0 * 7 + 1) & 0xFF) }
        var damaged = ReedSolomon.encode(data)
        for position in [0, 3, 8, 12, 17, 22] {
            damaged[position] ^= 0x5A
        }
        XCTAssertNil(ReedSolomon.decode(damaged))
    }
}
