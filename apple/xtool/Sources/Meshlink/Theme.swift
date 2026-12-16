import SwiftUI

/// Desktop-matched palette for the iOS client.
enum MeshTheme {
    static let ink = Color(hex: 0x06080C)
    static let panel = Color(hex: 0x0A0E14)
    static let plateTop = Color(hex: 0x0E141C)
    static let plateBottom = Color(hex: 0x090D12)
    static let hairline = Color.white.opacity(0.08)
    static let hairlineStrong = Color.white.opacity(0.15)
    static let text = Color(hex: 0xE9EEF1)
    static let muted = Color(hex: 0x8B99A4)
    static let faint = Color(hex: 0x6E7C87)
    static let ion = Color(hex: 0x5FE3CE)
    static let tint = Color(hex: 0x188175)
    static let amber = Color(hex: 0xE8B25C)
    static let coral = Color(hex: 0xF0716B)
}

extension Color {
    init(hex: UInt32) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255,
            opacity: 1
        )
    }
}

extension Font {
    static func meshDisplay(_ size: CGFloat, weight: Font.Weight = .semibold) -> Font {
        .system(size: size, weight: weight, design: .serif)
    }

    static func meshMicro(_ size: CGFloat = 10) -> Font {
        .system(size: size, weight: .semibold)
    }

    static func meshMono(_ size: CGFloat = 11) -> Font {
        .system(size: size, weight: .regular, design: .monospaced)
    }
}

struct MeshMicro: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text.uppercased())
            .font(.meshMicro())
            .tracking(1.4)
            .foregroundStyle(MeshTheme.faint)
    }
}

/// Floating dark glass panel with the desktop hairline border.
extension View {
    func meshPanel(radius: CGFloat = 22) -> some View {
        self
            .glassEffect(
                .regular.tint(MeshTheme.panel.opacity(0.82)),
                in: RoundedRectangle(cornerRadius: radius, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
            )
            .shadow(color: .black.opacity(0.35), radius: 18, x: 0, y: 8)
    }

    func meshCapsule() -> some View {
        self
            .glassEffect(.regular.tint(MeshTheme.panel.opacity(0.88)), in: Capsule())
            .overlay(Capsule().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
            .shadow(color: .black.opacity(0.25), radius: 10, x: 0, y: 4)
    }

    func meshField(radius: CGFloat = 16) -> some View {
        self
            .padding(14)
            .background(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(MeshTheme.panel.opacity(0.85))
            )
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
            )
    }

    func meshPlate(radius: CGFloat = 18) -> some View {
        self
            .background(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(MeshTheme.ink.opacity(0.72))
            )
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
            )
    }
}

/// Ink starfield and soft ion wash matching the desktop canvas.
struct MeshStarfield: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            MeshTheme.ink
            RadialGradient(
                colors: [MeshTheme.ion.opacity(0.06), .clear],
                center: UnitPoint(x: 0.45, y: 0.05),
                startRadius: 0,
                endRadius: 420
            )
            TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { timeline in
                Canvas { context, size in
                    let time = timeline.date.timeIntervalSinceReferenceDate
                    for index in 0 ..< 36 {
                        let unitX = noise(index * 13 + 7)
                        let unitY = noise(index * 29 + 3)
                        let speed = 0.10 + noise(index * 7) * 0.18
                        let drift = time * speed
                        let x = (unitX * size.width + drift).truncatingRemainder(dividingBy: size.width)
                        let wobble = sin(time * 0.05 + Double(index)) * 4
                        let y = unitY * size.height + wobble
                        let brightness = 0.05 + 0.15 * (0.5 + 0.5 * sin(time * 0.5 + Double(index)))
                        let radius = 0.5 + noise(index * 17) * 0.9
                        let dot = CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2)
                        context.fill(Path(ellipseIn: dot), with: .color(.white.opacity(brightness)))
                    }
                    let spark = CGRect(x: size.width * 0.68, y: size.height * 0.22, width: 2, height: 2)
                    context.fill(Path(ellipseIn: spark), with: .color(MeshTheme.ion.opacity(0.45)))
                }
            }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }

    private func noise(_ value: Int) -> Double {
        let raw = sin(Double(value) * 12.9898) * 43758.5453
        return raw - floor(raw)
    }
}
