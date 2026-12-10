import AppKit
import SwiftUI

enum Theme {
    static let ink = Color(hex: 0x06080C)
    static let panel = Color(hex: 0x0A0E14)
    static let plateTop = Color(hex: 0x0E141C)
    static let plateBottom = Color(hex: 0x090D12)
    static let hairline = Color.white.opacity(0.08)
    static let hairlineStrong = Color.white.opacity(0.15)
    static let text = Color(hex: 0xE9EEF1)
    static let muted = Color(hex: 0x8B99A4)
    static let faint = Color(hex: 0x55626C)
    static let ion = Color(hex: 0x5FE3CE)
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
    static func display(_ size: CGFloat, weight: Font.Weight = .semibold) -> Font {
        .system(size: size, weight: weight, design: .serif)
    }

    static func micro(_ size: CGFloat = 9) -> Font {
        .system(size: size, weight: .semibold)
    }

    static func mono(_ size: CGFloat = 10) -> Font {
        .system(size: size, weight: .regular, design: .monospaced)
    }
}

struct MicroLabel: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text.uppercased())
            .font(.micro())
            .tracking(1.4)
            .foregroundStyle(Theme.faint)
    }
}

struct Hairline: View {
    var body: some View {
        Rectangle()
            .fill(Theme.hairline)
            .frame(height: 1)
    }
}

/// A small orrery: two orbits and one travelling light.
struct OrbitalMark: View {
    var body: some View {
        Canvas { context, size in
            let outer = CGRect(x: 1, y: 4, width: size.width - 2, height: size.height - 8)
            context.stroke(
                Path(ellipseIn: outer),
                with: .color(Theme.ion.opacity(0.75)),
                lineWidth: 1
            )

            let inner = CGRect(
                x: size.width * 0.27,
                y: size.height * 0.22,
                width: size.width * 0.46,
                height: size.height * 0.46
            )
            context.stroke(
                Path(ellipseIn: inner),
                with: .color(Theme.text.opacity(0.35)),
                lineWidth: 0.8
            )

            let core = CGRect(x: size.width / 2 - 1.4, y: size.height / 2 - 1.4, width: 2.8, height: 2.8)
            context.fill(Path(ellipseIn: core), with: .color(Theme.ion))

            let moon = CGRect(x: size.width - 3.6, y: size.height / 2 - 1, width: 2, height: 2)
            context.fill(Path(ellipseIn: moon), with: .color(Theme.ion.opacity(0.9)))
        }
        .drawingGroup()
    }
}

/// A small drag handle for the custom header. The canvas stays clickable.
final class WindowDragView: NSView {
    override var mouseDownCanMoveWindow: Bool { true }

    override func mouseDown(with event: NSEvent) {
        window?.performDrag(with: event)
    }
}

struct WindowDragArea: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        WindowDragView()
    }

    func updateNSView(_ nsView: NSView, context: Context) {}
}

/// Lets the whole window drag from the custom header.
struct WindowConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async {
            guard let window = view.window else { return }
            window.titlebarAppearsTransparent = true
            window.titleVisibility = .hidden
            window.backgroundColor = NSColor(Theme.ink)

        }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {}
}
