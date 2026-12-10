import SwiftUI

/// A quiet drift of distant light. It is texture, not a feature.
struct Starfield: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { timeline in
            Canvas { context, size in
                let time = timeline.date.timeIntervalSinceReferenceDate
                let count = 36

                for index in 0 ..< count {
                    let unitX = noise(index * 13 + 7)
                    let unitY = noise(index * 29 + 3)
                    let speed = 0.10 + noise(index * 7) * 0.18
                    let drift = time * speed

                    let x = (unitX * size.width + drift).truncatingRemainder(dividingBy: size.width)
                    let wobble = sin(time * 0.05 + Double(index)) * 4
                    let y = (unitY * size.height + wobble)
                    let brightness = 0.05 + 0.15 * (0.5 + 0.5 * sin(time * 0.5 + Double(index)))
                    let radius = 0.5 + noise(index * 17) * 0.9

                    let dot = CGRect(
                        x: x - radius,
                        y: y - radius,
                        width: radius * 2,
                        height: radius * 2
                    )
                    context.fill(
                        Path(ellipseIn: dot),
                        with: .color(Color.white.opacity(brightness))
                    )
                }

                let ion = CGRect(
                    x: size.width * 0.68 + sin(time * 0.06) * 8,
                    y: size.height * 0.22,
                    width: 2,
                    height: 2
                )
                context.fill(
                    Path(ellipseIn: ion),
                    with: .color(Theme.ion.opacity(0.45))
                )
            }
        }
        .background(
            RadialGradient(
                colors: [Theme.ion.opacity(0.045), .clear],
                center: UnitPoint(x: 0.45, y: 0.05),
                startRadius: 0,
                endRadius: 420
            )
        )
        .allowsHitTesting(false)
    }

    private func noise(_ value: Int) -> Double {
        let raw = sin(Double(value) * 12.9898) * 43758.5453
        return raw - floor(raw)
    }
}
