import MeshlinkKit
import SwiftUI

/// Apple Watch-style pairing cloud. The whole sphere is one particle
/// population. Particles inside a centered square carry the visual code by
/// tint: warm white for 1 bits and pale blue for 0 bits. Particles outside the
/// square use a neutral mix, so the cloud stays a uniform roiling sphere with
/// no visible code tile or grid.
struct PairingCloudView: View {
    enum Mode {
        case waiting
        case confirming
    }

    let frames: [VisualCodeFrame]
    let mode: Mode
    private let particles: [CloudParticle]

    private static let canvas: CGFloat = 360
    private static let codeHalf: CGFloat = 0.54
    private static let warm = Color(red: 1.0, green: 0.975, blue: 0.94)
    private static let cool = Color(red: 0.72, green: 0.82, blue: 1.0)

    init(link: String, mode: Mode) {
        self.frames = VisualCode.frames(for: link) ?? []
        self.mode = mode
        self.particles = CloudParticle.make(count: 6_800)
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30.0, paused: false)) { timeline in
            let seconds = timeline.date.timeIntervalSinceReferenceDate
            let index = frames.isEmpty
                ? 0
                : Int(seconds * VisualCode.frameRate) % frames.count
            Canvas { context, size in
                draw(
                    &context,
                    size: size,
                    time: seconds,
                    frame: frames.isEmpty ? nil : frames[index]
                )
            }
        }
        .frame(width: Self.canvas, height: Self.canvas)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Pairing cloud")
    }

    private func draw(
        _ context: inout GraphicsContext,
        size: CGSize,
        time: Double,
        frame: VisualCodeFrame?
    ) {
        let center = CGPoint(x: size.width / 2, y: size.height / 2)
        let half = min(size.width, size.height) / 2
        let pace = mode == .confirming ? 1.25 : 1.0
        let clock = time * pace

        // Soft ion core glow.
        context.fill(
            Path(ellipseIn: CGRect(
                x: center.x - half * 0.94,
                y: center.y - half * 0.94,
                width: half * 1.88,
                height: half * 1.88
            )),
            with: .radialGradient(
                Gradient(colors: [
                    Theme.ion.opacity(0.15),
                    Color(red: 0.45, green: 0.55, blue: 1.0).opacity(0.06),
                    .clear,
                ]),
                center: center,
                startRadius: 0,
                endRadius: half * 0.94
            )
        )

        for particle in particles {
            let angle = particle.phase
                + clock * particle.speed * (0.20 + 0.12 * particle.z)
                + 0.45 * sin(clock * 0.6 + particle.wobble + particle.z * 2.0)
            let radius = 1.0 + 0.04 * sin(clock * 0.8 + particle.wobble)
            let x = (particle.x * cos(angle) - particle.y * sin(angle)) * radius
            let y = (particle.x * sin(angle) + particle.y * cos(angle)) * radius
            let depth = (particle.z + 1.0) / 2.0
            let point = CGPoint(
                x: center.x + CGFloat(x) * half,
                y: center.y + CGFloat(y) * half
            )

            let color: Color
            if let frame, abs(x) <= Self.codeHalf, abs(y) <= Self.codeHalf {
                let column = min(
                    max(Int((x + Self.codeHalf) / (Self.codeHalf * 2) * 15), 0),
                    14
                )
                let row = min(
                    max(Int((y + Self.codeHalf) / (Self.codeHalf * 2) * 15), 0),
                    14
                )
                color = frame.bit(row: row, column: column) ? Self.warm : Self.cool
            } else if particle.tint < 0.47 {
                color = Self.warm
            } else {
                color = Self.cool
            }

            let dot = CGFloat(particle.size) * (0.75 + 0.50 * depth)
            let alpha = 0.58 + 0.36 * depth
            let rect = CGRect(
                x: point.x - dot,
                y: point.y - dot,
                width: dot * 2,
                height: dot * 2
            )
            context.fill(Path(ellipseIn: rect), with: .color(color.opacity(alpha)))
        }
    }
}

private struct CloudParticle {
    let x: Double
    let y: Double
    let z: Double
    let phase: Double
    let wobble: Double
    let speed: Double
    let size: Double
    let tint: Double

    static func make(count: Int) -> [CloudParticle] {
        var state: UInt64 = 0x9E37_79B9_7F4A_7C15
        func next() -> Double {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double((state >> 11) & 0xFFFF) / 65_535.0
        }
        return (0 ..< count).map { _ in
            let cosTheta = next() * 2 - 1
            let sinTheta = sqrt(max(0, 1 - cosTheta * cosTheta))
            let theta = next() * .pi * 2
            let radius = cbrt(next()) * 0.94
            return CloudParticle(
                x: radius * sinTheta * cos(theta),
                y: radius * sinTheta * sin(theta),
                z: cosTheta * radius,
                phase: next() * .pi * 2,
                wobble: next() * .pi * 2,
                speed: 0.55 + next() * 0.75,
                size: 0.35 + next() * 0.45,
                tint: next()
            )
        }
    }
}
