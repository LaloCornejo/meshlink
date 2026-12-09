import AppKit
import CoreGraphics
import Foundation

let size = 1024
let output = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "app-icon.png"

guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: size,
    pixelsHigh: size,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    FileHandle.standardError.write(Data("cannot allocate bitmap\n".utf8))
    exit(1)
}

NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
guard let ctx = NSGraphicsContext.current?.cgContext else { exit(1) }

let inset: CGFloat = 52
let rect = CGRect(x: inset, y: inset, width: CGFloat(size) - inset * 2, height: CGFloat(size) - inset * 2)
let squircle = CGPath(roundedRect: rect, cornerWidth: 220, cornerHeight: 220, transform: nil)

ctx.saveGState()
ctx.addPath(squircle)
ctx.clip()

let background = CGGradient(
    colorsSpace: CGColorSpaceCreateDeviceRGB(),
    colors: [
        NSColor(calibratedRed: 0.055, green: 0.07, blue: 0.105, alpha: 1).cgColor,
        NSColor(calibratedRed: 0.015, green: 0.018, blue: 0.028, alpha: 1).cgColor,
    ] as CFArray,
    locations: [0, 1]
)!
ctx.drawLinearGradient(
    background,
    start: CGPoint(x: 0, y: CGFloat(size)),
    end: CGPoint(x: CGFloat(size), y: 0),
    options: []
)

let halo = CGGradient(
    colorsSpace: CGColorSpaceCreateDeviceRGB(),
    colors: [
        NSColor(calibratedRed: 0.36, green: 0.74, blue: 1.0, alpha: 0.20).cgColor,
        NSColor(calibratedRed: 0.36, green: 0.74, blue: 1.0, alpha: 0.0).cgColor,
    ] as CFArray,
    locations: [0, 1]
)!
ctx.drawRadialGradient(
    halo,
    startCenter: CGPoint(x: 512, y: 512),
    startRadius: 0,
    endCenter: CGPoint(x: 512, y: 512),
    endRadius: 430,
    options: []
)

var seed: UInt64 = 0x5EED_1234_ABCD
func random() -> Double {
    seed = seed &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
    return Double((seed >> 11) & 0xFFFF_FFFF) / Double(0xFFFF_FFFF)
}

// Cloud of points, projected sphere.
for index in 0 ..< 520 {
    let theta = random() * .pi * 2
    let phi = acos(2 * random() - 1)
    let radius = 150 + random() * 185
    let perspective = 0.72 + random() * 0.28
    let x = 512 + sin(phi) * cos(theta) * radius * perspective
    let y = 512 + sin(phi) * sin(theta) * radius * 0.78 * perspective
    let depth = cos(phi) * 0.5 + 0.5
    let alpha = 0.10 + depth * 0.62
    let dot = 2.0 + depth * 4.2
    if index % 17 == 0 {
        ctx.setFillColor(NSColor(calibratedRed: 0.62, green: 0.90, blue: 1.0, alpha: alpha).cgColor)
    } else {
        ctx.setFillColor(NSColor(calibratedRed: 0.30, green: 0.64, blue: 0.92, alpha: alpha * 0.85).cgColor)
    }
    ctx.fillEllipse(in: CGRect(x: x - dot / 2, y: y - dot / 2, width: dot, height: dot))
}

// Pairing ring.
ctx.setLineWidth(3.0)
ctx.setStrokeColor(NSColor(calibratedRed: 0.70, green: 0.92, blue: 1.0, alpha: 0.30).cgColor)
ctx.strokeEllipse(in: CGRect(x: 512 - 232, y: 512 - 232, width: 464, height: 464))

// Bright anchor pair, the two peers.
for point in [CGPoint(x: 402, y: 604), CGPoint(x: 640, y: 430)] {
    let glow = CGGradient(
        colorsSpace: CGColorSpaceCreateDeviceRGB(),
        colors: [
            NSColor(calibratedRed: 0.80, green: 0.96, blue: 1.0, alpha: 0.95).cgColor,
            NSColor(calibratedRed: 0.35, green: 0.75, blue: 1.0, alpha: 0.0).cgColor,
        ] as CFArray,
        locations: [0, 1]
    )!
    ctx.drawRadialGradient(
        glow,
        startCenter: point,
        startRadius: 0,
        endCenter: point,
        endRadius: 46,
        options: []
    )
    ctx.setFillColor(NSColor(calibratedRed: 0.90, green: 0.98, blue: 1.0, alpha: 1).cgColor)
    ctx.fillEllipse(in: CGRect(x: point.x - 7, y: point.y - 7, width: 14, height: 14))
}

// Hairline border.
ctx.restoreGState()
ctx.addPath(squircle)
ctx.setLineWidth(2.0)
ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.10).cgColor)
ctx.strokePath()

NSGraphicsContext.restoreGraphicsState()

guard let data = rep.representation(using: .png, properties: [:]) else { exit(1) }
try data.write(to: URL(fileURLWithPath: output))
print(output)
