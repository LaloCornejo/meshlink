import CoreGraphics
import Foundation

/// Recovers visual pairing frames from a camera-image buffer.
///
/// The pairing cloud is a uniform particle sphere. Particles inside a centered
/// square code region carry the frame: warm white particles are 1 bits and
/// pale blue particles are 0 bits. This sampler finds the sphere center and
/// bright bounds, tries a small range of sizes and offsets, and classifies
/// each 15 by 15 cell by warm-versus-cool brightness.
public struct VisualCodeCapture {
    private var decoder = VisualCodeDecoder()

    private static let fractions: [CGFloat] = [
        0.605, 0.6025, 0.6075, 0.60, 0.61, 0.5975, 0.6125, 0.595, 0.615, 0.5925,
        0.6175, 0.59, 0.62, 0.5875, 0.6225, 0.585, 0.625, 0.58, 0.63, 0.575,
        0.635, 0.57, 0.64, 0.565, 0.645, 0.56, 0.65, 0.55, 0.66, 0.54, 0.67,
        0.53, 0.52, 0.50, 0.68, 0.70, 0.72, 0.75, 0.78, 0.82, 0.86, 0.90, 0.95,
        1.0, 1.05,
    ]
    private static let offsets: [(CGFloat, CGFloat)] = [
        (0, 0), (-0.008, 0), (0, -0.008), (0, 0.008),
        (0.008, 0), (-0.008, -0.008), (-0.008, 0.008), (0.008, -0.008),
        (0.008, 0.008), (-0.016, 0), (0, -0.016), (0, 0.016),
        (0.016, 0), (-0.016, -0.008), (-0.016, 0.008), (-0.008, -0.016),
        (-0.008, 0.016), (0.008, -0.016), (0.008, 0.016), (0.016, -0.008),
        (0.016, 0.008), (-0.016, -0.016), (-0.016, 0.016), (0.016, -0.016),
        (0.016, 0.016), (-0.024, 0), (0, -0.024), (0, 0.024),
        (0.024, 0), (-0.024, -0.008), (-0.024, 0.008), (-0.008, -0.024),
        (-0.008, 0.024), (0.008, -0.024), (0.008, 0.024), (0.024, -0.008),
        (0.024, 0.008), (-0.024, -0.016), (-0.024, 0.016), (-0.016, -0.024),
        (-0.016, 0.024), (0.016, -0.024), (0.016, 0.024), (0.024, -0.016),
        (0.024, 0.016), (-0.032, 0), (0, -0.032), (0, 0.032),
        (0.032, 0), (-0.032, -0.008), (-0.032, 0.008), (-0.008, -0.032),
        (-0.008, 0.032), (0.008, -0.032), (0.008, 0.032), (0.032, -0.008),
        (0.032, 0.008), (-0.024, -0.024), (-0.024, 0.024), (0.024, -0.024),
        (0.024, 0.024), (-0.032, -0.016), (-0.032, 0.016), (-0.016, -0.032),
        (-0.016, 0.032), (0.016, -0.032), (0.016, 0.032), (0.032, -0.016),
        (0.032, 0.016), (-0.032, -0.024), (-0.032, 0.024), (-0.024, -0.032),
        (-0.024, 0.032), (0.024, -0.032), (0.024, 0.032), (0.032, -0.024),
        (0.032, 0.024), (-0.032, -0.032), (-0.032, 0.032), (0.032, -0.032),
        (0.032, 0.032),
    ]

    private enum RegionResult {
        case none
        case accepted
        case link(String)
    }

    public init() {}

    public mutating func reset() {
        decoder.reset()
    }

    /// Process one square RGBA8 image. Returns a link once every needed frame
    /// has been accepted.
    public mutating func process(rgba: [UInt8], side: Int) -> String? {
        guard side > 48, rgba.count >= side * side * 4 else { return nil }
        guard let cloud = Self.brightBounds(rgba, side: side) else { return nil }
        // The cloud is a uniform sphere, so its brightness centroid is the
        // canvas center. Bounding-box center is noisier because a few edge
        // particles decide the extremes.
        let center = Self.cloudCenter(rgba, side: side) ?? CGPoint(x: cloud.midX, y: cloud.midY)
        // The code region is a square in the world, so sample a square even
        // when the bright particle bounds are slightly wider or taller.
        let base = (cloud.width + cloud.height) / 2
        for offset in Self.offsets {
            let centerX = center.x + offset.0 * cloud.width
            let centerY = center.y + offset.1 * cloud.height
            for fraction in Self.fractions {
                let sampleSide = base * fraction
                let result = decodeRegion(
                    rgba,
                    side: side,
                    centerX: centerX,
                    centerY: centerY,
                    width: sampleSide,
                    height: sampleSide
                )
                switch result {
                case .none:
                    continue
                case .accepted:
                    return nil
                case .link(let link):
                    return link
                }
            }
        }
        return nil
    }

    static func cloudCenter(_ rgba: [UInt8], side: Int) -> CGPoint? {
        var sumX = 0.0
        var sumY = 0.0
        var total = 0.0
        for y in 0 ..< side {
            let row = y * side * 4
            for x in 0 ..< side {
                let offset = row + x * 4
                let luma = Double(Int(rgba[offset]) + Int(rgba[offset + 1]) + Int(rgba[offset + 2])) / 3.0
                let weight = luma - 60.0
                guard weight > 0 else { continue }
                sumX += weight * Double(x)
                sumY += weight * Double(y)
                total += weight
            }
        }
        guard total > 500 else { return nil }
        return CGPoint(x: sumX / total, y: sumY / total)
    }

    static func brightBounds(_ rgba: [UInt8], side: Int) -> CGRect? {
        var maximum = 0
        var pixel = 0
        while pixel * 4 + 2 < rgba.count {
            let offset = pixel * 4
            let luma = (Int(rgba[offset]) + Int(rgba[offset + 1]) + Int(rgba[offset + 2])) / 3
            if luma > maximum { maximum = luma }
            pixel += 1
        }
        guard maximum > 100 else { return nil }
        let threshold = max(70, maximum * 65 / 100)

        var mask = [Bool](repeating: false, count: side * side)
        pixel = 0
        while pixel < mask.count, pixel * 4 + 2 < rgba.count {
            let offset = pixel * 4
            let luma = (Int(rgba[offset]) + Int(rgba[offset + 1]) + Int(rgba[offset + 2])) / 3
            mask[pixel] = luma > threshold
            pixel += 1
        }

        var minX = side
        var minY = side
        var maxX = -1
        var maxY = -1
        var count = 0
        for y in 0 ..< side {
            for x in 0 ..< side {
                let position = y * side + x
                guard mask[position] else { continue }
                // A bright pixel needs a bright neighbor, which drops isolated
                // sparks and keeps real code particles.
                let hasNeighbor =
                    (x > 0 && mask[position - 1])
                    || (x < side - 1 && mask[position + 1])
                    || (y > 0 && mask[position - side])
                    || (y < side - 1 && mask[position + side])
                guard hasNeighbor else { continue }
                count += 1
                if x < minX { minX = x }
                if x > maxX { maxX = x }
                if y < minY { minY = y }
                if y > maxY { maxY = y }
            }
        }
        guard count > 40, maxX >= minX, maxY >= minY else { return nil }
        let width = maxX - minX + 1
        let height = maxY - minY + 1
        guard width > 20, height > 20, width < side - 4, height < side - 4 else { return nil }
        return CGRect(
            x: CGFloat(minX),
            y: CGFloat(minY),
            width: CGFloat(width),
            height: CGFloat(height)
        )
    }

    private mutating func decodeRegion(
        _ rgba: [UInt8],
        side: Int,
        centerX: CGFloat,
        centerY: CGFloat,
        width: CGFloat,
        height: CGFloat
    ) -> RegionResult {
        let originX = centerX - width / 2
        let originY = centerY - height / 2
        let cellWidth = width / 15
        let cellHeight = height / 15
        let steps = min(9, max(5, Int(min(cellWidth, cellHeight).rounded())))
        var score = [Double](repeating: 0, count: 225)
        for row in 0 ..< 15 {
            for column in 0 ..< 15 {
                let left = originX + CGFloat(column) * cellWidth
                let top = originY + CGFloat(row) * cellHeight
                var vote = 0.0
                for iy in 0 ..< steps {
                    let y = Int((top + (CGFloat(iy) + 0.5) / CGFloat(steps) * cellHeight).rounded())
                    guard y >= 0, y < side else { continue }
                    for ix in 0 ..< steps {
                        let x = Int((left + (CGFloat(ix) + 0.5) / CGFloat(steps) * cellWidth).rounded())
                        guard x >= 0, x < side else { continue }
                        let offset = (y * side + x) * 4
                        let r = Double(rgba[offset])
                        let g = Double(rgba[offset + 1])
                        let b = Double(rgba[offset + 2])
                        let luma = (r + g + b) / 3.0
                        guard luma > 45 else { continue }
                        let weight = luma - 45.0
                        // Warm white particles carry 1 bits; cool pale-blue
                        // particles carry 0 bits.
                        vote += (r - b > -5) ? weight : -weight
                    }
                }
                score[row * 15 + column] = vote
            }
        }

        let sorted = score.sorted()
        func percentile(_ fraction: Double) -> Double {
            let position = min(max(Int(Double(sorted.count - 1) * fraction), 0), sorted.count - 1)
            return sorted[position]
        }
        let low = sorted[0]
        let high = sorted[sorted.count - 1]
        guard high - low > 20 else { return .none }
        let maximum = max(abs(low), abs(high))
        let thresholds: [Double] = [
            0,
            (low + high) * 0.5,
            (percentile(0.20) + percentile(0.80)) * 0.5,
            score.reduce(0, +) / Double(score.count),
            percentile(0.40),
            percentile(0.50),
            percentile(0.60),
            percentile(0.70),
            -maximum * 0.1,
            maximum * 0.1,
            -maximum * 0.25,
            maximum * 0.25,
            -50,
            50,
            -100,
            100,
        ]
        var seen = Set<Int>()
        for threshold in thresholds {
            let key = Int(threshold.rounded())
            guard seen.insert(key).inserted else { continue }
            let bits = score.map { $0 > threshold }
            guard VisualCodeDecoder.accepts(bits) else { continue }
            if let link = decoder.submit(bits: bits) {
                return .link(link)
            }
            return .accepted
        }
        return .none
    }
}
