import XCTest
@testable import MeshlinkKit

final class VisualCodeTests: XCTestCase {
    func testRoundTripAllRotations() throws {
        let link = "meshlink://pair?v=1&h=192.168.100.21&p=47802&tp=47800&d=AAECAwQFBgcICQoLDA0ODw"
        let frames = try XCTUnwrap(VisualCode.frames(for: link))
        XCTAssertEqual(frames.count, VisualCode.frameCount)
        var decoder = VisualCodeDecoder()
        var decoded: String?
        for frame in frames {
            let bits = rotate(frame.bits, times: frame.index % 4)
            if let result = decoder.submit(bits: bits) {
                decoded = result
            }
        }
        XCTAssertEqual(decoded, link)
    }

    func testCellErrorsAreCorrected() throws {
        let link = "meshlink://pair?v=1&h=10.0.64.2&p=47802&tp=47800&d=AAECAwQFBgcICQoLDA0ODw"
        let frames = try XCTUnwrap(VisualCode.frames(for: link))
        var damaged = frames[0].bits
        // Flip five data cells; Reed-Solomon corrects up to five byte errors.
        for index in [8 * 15 + 7, 7 * 15 + 8, 9 * 15 + 6, 10 * 15 + 9] {
            damaged[index].toggle()
        }
        let frame = try XCTUnwrap(VisualCodeDecoder.decodeFrame(damaged))
        XCTAssertEqual(frame.index, 0)
        var many = frames[0].bits
        for row in 4 ..< 10 {
            for column in 3 ..< 12 {
                many[row * 15 + column].toggle()
            }
        }
        XCTAssertNil(VisualCodeDecoder.decodeFrame(many))
    }

    func testLongLinkUsesMoreFrames() throws {
        let link = "meshlink://pair?v=1&h=macbook-pro-with-a-long-name.local&p=47802&tp=47800&d="
            + String(repeating: "A", count: 12)
        XCTAssertLessThanOrEqual(link.utf8.count, VisualCode.maxLinkLength)
        let frames = try XCTUnwrap(VisualCode.frames(for: link))
        var decoder = VisualCodeDecoder()
        var decoded: String?
        for frame in frames {
            if let result = decoder.submit(bits: frame.bits) {
                decoded = result
            }
        }
        XCTAssertEqual(decoded, link)
    }

    func testTooLongLinkIsRejected() {
        let link = "meshlink://pair?d=" + String(repeating: "A", count: VisualCode.maxLinkLength)
        XCTAssertNil(VisualCode.frames(for: link))
    }

    func testCaptureReadsCloudFrames() throws {
        let link = "meshlink://pair?v=1&h=192.168.100.21&p=47802&tp=47800&d=AAECAwQFBgcICQoLDA0ODw"
        let frames = try XCTUnwrap(VisualCode.frames(for: link))
        let side = 360
        let half = 180.0
        let codeHalf = 0.54
        var rng = TestRandom(seed: 7)
        // Mirror the renderer: one uniform particle sphere. Only the tint of
        // particles inside the centered code square changes between frames.
        var dots: [(x: Double, y: Double, radius: Int, warm: Bool, code: Bool, column: Int, row: Int)] = []
        for _ in 0 ..< 6800 {
            let radius = pow(rng.next(), 1.0 / 3.0) * 0.94
            let cosTheta = rng.next() * 2 - 1
            let sinTheta = sqrt(max(0, 1 - cosTheta * cosTheta))
            let theta = rng.next() * .pi * 2
            let nx = radius * sinTheta * cos(theta)
            let ny = radius * sinTheta * sin(theta)
            let depth = (cosTheta * radius + 1.0) / 2.0
            let size = 0.35 + rng.next() * 0.45
            let tint = rng.next()
            let inside = abs(nx) <= codeHalf && abs(ny) <= codeHalf
            let column = min(max(Int((nx + codeHalf) / (codeHalf * 2) * 15), 0), 14)
            let row = min(max(Int((ny + codeHalf) / (codeHalf * 2) * 15), 0), 14)
            let dot = size * (0.75 + 0.50 * depth)
            dots.append((
                x: half + nx * half,
                y: half + ny * half,
                radius: max(1, Int((dot * 1.6).rounded())),
                warm: tint < 0.47,
                code: inside,
                column: column,
                row: row
            ))
        }
        var capture = VisualCodeCapture()
        var decoded: String?
        for frame in frames {
            var rgba = [UInt8](repeating: 0, count: side * side * 4)
            for i in stride(from: 0, to: rgba.count, by: 4) {
                rgba[i] = 10
                rgba[i + 1] = 14
                rgba[i + 2] = 20
                rgba[i + 3] = 255
            }
            for dot in dots {
                let warm = dot.code ? frame.bit(row: dot.row, column: dot.column) : dot.warm
                let color: (Int, Int, Int) = warm ? (255, 249, 240) : (184, 209, 255)
                let cx = Int(dot.x.rounded())
                let cy = Int(dot.y.rounded())
                for yy in (cy - dot.radius) ... (cy + dot.radius) where yy >= 0 && yy < side {
                    for xx in (cx - dot.radius) ... (cx + dot.radius) where xx >= 0 && xx < side {
                        let dx = Double(xx - cx)
                        let dy = Double(yy - cy)
                        guard dx * dx + dy * dy <= Double(dot.radius * dot.radius) else { continue }
                        let offset = (yy * side + xx) * 4
                        rgba[offset] = UInt8(color.0)
                        rgba[offset + 1] = UInt8(color.1)
                        rgba[offset + 2] = UInt8(color.2)
                    }
                }
            }
            if let result = capture.process(rgba: rgba, side: side) {
                decoded = result
            }
        }
        XCTAssertEqual(decoded, link)
    }
}

private struct TestRandom {
    private var state: UInt64
    init(seed: UInt64) { state = seed &+ 0x9E37_79B9_7F4A_7C15 }
    mutating func next() -> Double {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return Double((state >> 11) & 0xFFFF) / 65_535.0
    }
}

private func rotate(_ bits: [Bool], times: Int) -> [Bool] {
    var grid = bits
    let side = VisualCode.side
    for _ in 0 ..< times {
        var next = [Bool](repeating: false, count: side * side)
        for row in 0 ..< side {
            for column in 0 ..< side {
                next[column * side + (side - 1 - row)] = grid[row * side + column]
            }
        }
        grid = next
    }
    return grid
}
