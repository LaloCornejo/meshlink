import CoreGraphics
import Foundation

enum DevicePlatform: String, Codable, CaseIterable {
    case mac
    case windows
    case iphone
    case ipad
    case unknown

    var label: String {
        switch self {
        case .mac: "Mac"
        case .windows: "Windows"
        case .iphone: "iPhone"
        case .ipad: "iPad"
        case .unknown: "Device"
        }
    }

    var symbol: String {
        switch self {
        case .mac: "laptopcomputer"
        case .windows: "pc"
        case .iphone: "iphone"
        case .ipad: "ipad"
        case .unknown: "display"
        }
    }

    static func inferred(from name: String) -> DevicePlatform {
        let value = name.lowercased()
        if value.contains("mac") || value.contains("book") { return .mac }
        if value.contains("pc") || value.contains("windows") { return .windows }
        if value.contains("iphone") { return .iphone }
        if value.contains("ipad") { return .ipad }
        return .unknown
    }
}

struct Plate: Identifiable, Codable, Equatable {
    var id: String
    var name: String
    var platform: DevicePlatform
    var screenWidth: Int
    var screenHeight: Int
    var x: Double
    var y: Double
    var online: Bool
    var carriesPointer: Bool
    var carriesKeyboard: Bool
    var address: String?
    var displayID: UInt32?

    var canvasSize: CGSize {
        CGSize(
            width: CGFloat(screenWidth) * Layout.scale,
            height: CGFloat(screenHeight) * Layout.scale
        )
    }

    var frame: CGRect {
        CGRect(x: x, y: y, width: Double(canvasSize.width), height: Double(canvasSize.height))
    }

    var isLocal: Bool { id == "local" }
}

struct Bridge: Identifiable, Equatable {
    let id: String
    let aID: String
    let bID: String
    let aEdge: ScreenEdge
    let bEdge: ScreenEdge
    let start: CGPoint
    let end: CGPoint

    var mid: CGPoint {
        CGPoint(x: (start.x + end.x) / 2, y: (start.y + end.y) / 2)
    }

    var isVertical: Bool { abs(start.x - end.x) < 0.6 }

    func other(than id: String) -> String {
        aID == id ? bID : aID
    }

    func edge(for id: String) -> ScreenEdge {
        aID == id ? aEdge : bEdge
    }
}

enum ScreenEdge: String, Equatable {
    case left
    case right
    case top
    case bottom

    var label: String { rawValue.capitalized }
}

enum Layout {
    /// Screen points to canvas points.
    static let scale: CGFloat = 0.16
    static let snap: CGFloat = 28
    static let minOverlap: CGFloat = 34
    static let gap: CGFloat = 28
}

struct DockResult {
    let position: CGPoint
    let guide: CGRect
}

enum LayoutEngine {
    static func bridges(_ plates: [Plate]) -> [Bridge] {
        var result: [Bridge] = []
        for i in plates.indices {
            for j in plates.indices where j > i {
                guard let bridge = bridge(plates[i], plates[j]) else { continue }
                result.append(bridge)
            }
        }
        return result
    }

    private static func bridge(_ a: Plate, _ b: Plate) -> Bridge? {
        let af = a.frame
        let bf = b.frame
        let verticalOverlap = min(af.maxY, bf.maxY) - max(af.minY, bf.minY)
        let horizontalOverlap = min(af.maxX, bf.maxX) - max(af.minX, bf.minX)
        let tolerance: CGFloat = 1.5

        var candidates: [(CGFloat, Bridge)] = []

        if verticalOverlap >= Layout.minOverlap {
            if abs(af.maxX - bf.minX) <= tolerance {
                let y0 = max(af.minY, bf.minY)
                let y1 = min(af.maxY, bf.maxY)
                candidates.append((verticalOverlap, Bridge(
                    id: "\(a.id)-\(b.id)-v",
                    aID: a.id,
                    bID: b.id,
                    aEdge: .right,
                    bEdge: .left,
                    start: CGPoint(x: af.maxX, y: y0),
                    end: CGPoint(x: af.maxX, y: y1)
                )))
            }
            if abs(bf.maxX - af.minX) <= tolerance {
                let y0 = max(af.minY, bf.minY)
                let y1 = min(af.maxY, bf.maxY)
                candidates.append((verticalOverlap, Bridge(
                    id: "\(a.id)-\(b.id)-v2",
                    aID: a.id,
                    bID: b.id,
                    aEdge: .left,
                    bEdge: .right,
                    start: CGPoint(x: af.minX, y: y0),
                    end: CGPoint(x: af.minX, y: y1)
                )))
            }
        }

        if horizontalOverlap >= Layout.minOverlap {
            if abs(af.maxY - bf.minY) <= tolerance {
                let x0 = max(af.minX, bf.minX)
                let x1 = min(af.maxX, bf.maxX)
                candidates.append((horizontalOverlap, Bridge(
                    id: "\(a.id)-\(b.id)-h",
                    aID: a.id,
                    bID: b.id,
                    aEdge: .bottom,
                    bEdge: .top,
                    start: CGPoint(x: x0, y: af.maxY),
                    end: CGPoint(x: x1, y: af.maxY)
                )))
            }
            if abs(bf.maxY - af.minY) <= tolerance {
                let x0 = max(af.minX, bf.minX)
                let x1 = min(af.maxX, bf.maxX)
                candidates.append((horizontalOverlap, Bridge(
                    id: "\(a.id)-\(b.id)-h2",
                    aID: a.id,
                    bID: b.id,
                    aEdge: .top,
                    bEdge: .bottom,
                    start: CGPoint(x: x0, y: af.minY),
                    end: CGPoint(x: x1, y: af.minY)
                )))
            }
        }

        // Corner touches produce two candidates; the longer shared edge wins.
        return candidates.max(by: { $0.0 < $1.0 })?.1
    }

    static func snap(_ plate: Plate, proposed: CGPoint, others: [Plate]) -> DockResult? {
        let size = plate.canvasSize
        var best: (distance: CGFloat, result: DockResult)?

        for other in others where other.id != plate.id {
            let of = other.frame

            func consider(_ distance: CGFloat, _ point: CGPoint, _ guide: CGRect) {
                if best == nil || distance < best!.distance {
                    best = (distance, DockResult(position: point, guide: guide))
                }
            }

            // Right of the other screen.
            if abs(proposed.x - of.maxX) <= Layout.snap {
                let overlap = min(of.maxY, proposed.y + size.height) - max(of.minY, proposed.y)
                if overlap >= Layout.minOverlap {
                    let guide = CGRect(x: of.maxX - 1, y: max(of.minY, proposed.y), width: 2, height: overlap)
                    consider(abs(proposed.x - of.maxX), CGPoint(x: of.maxX, y: proposed.y), guide)
                }
            }

            // Left of the other screen.
            let leftX = of.minX - size.width
            if abs(proposed.x - leftX) <= Layout.snap {
                let overlap = min(of.maxY, proposed.y + size.height) - max(of.minY, proposed.y)
                if overlap >= Layout.minOverlap {
                    let guide = CGRect(x: of.minX - 1, y: max(of.minY, proposed.y), width: 2, height: overlap)
                    consider(abs(proposed.x - leftX), CGPoint(x: leftX, y: proposed.y), guide)
                }
            }

            // Below the other screen.
            if abs(proposed.y - of.maxY) <= Layout.snap {
                let overlap = min(of.maxX, proposed.x + size.width) - max(of.minX, proposed.x)
                if overlap >= Layout.minOverlap {
                    let guide = CGRect(x: max(of.minX, proposed.x), y: of.maxY - 1, width: overlap, height: 2)
                    consider(abs(proposed.y - of.maxY), CGPoint(x: proposed.x, y: of.maxY), guide)
                }
            }

            // Above the other screen.
            let topY = of.minY - size.height
            if abs(proposed.y - topY) <= Layout.snap {
                let overlap = min(of.maxX, proposed.x + size.width) - max(of.minX, proposed.x)
                if overlap >= Layout.minOverlap {
                    let guide = CGRect(x: max(of.minX, proposed.x), y: of.minY - 1, width: overlap, height: 2)
                    consider(abs(proposed.y - topY), CGPoint(x: proposed.x, y: topY), guide)
                }
            }
        }

        return best?.result
    }
}

extension Data {
    var hex: String {
        map { String(format: "%02x", $0) }.joined()
    }
}
