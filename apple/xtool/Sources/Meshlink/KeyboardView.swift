import SwiftUI

struct KeySpec: Identifiable {
    let id = UUID()
    let label: String
    let usage: UInt16
    let units: CGFloat
    let modifier: Bool

    init(_ label: String, _ usage: UInt16, units: CGFloat = 1, modifier: Bool = false) {
        self.label = label
        self.usage = usage
        self.units = units
        self.modifier = modifier
    }
}

struct KeyboardView: View {
    @ObservedObject var model: RemoteInputModel
    var compact = false

    private static let rows: [[KeySpec]] = [
        [
            KeySpec("1", 0x1E), KeySpec("2", 0x1F), KeySpec("3", 0x20), KeySpec("4", 0x21),
            KeySpec("5", 0x22), KeySpec("6", 0x23), KeySpec("7", 0x24), KeySpec("8", 0x25),
            KeySpec("9", 0x26), KeySpec("0", 0x27), KeySpec("⌫", 0x2A, units: 1.5),
        ],
        [
            KeySpec("q", 0x14), KeySpec("w", 0x1A), KeySpec("e", 0x08), KeySpec("r", 0x15),
            KeySpec("t", 0x17), KeySpec("y", 0x1C), KeySpec("u", 0x18), KeySpec("i", 0x0C),
            KeySpec("o", 0x12), KeySpec("p", 0x13), KeySpec("↩", 0x28, units: 1.5),
        ],
        [
            KeySpec("a", 0x04), KeySpec("s", 0x16), KeySpec("d", 0x07), KeySpec("f", 0x09),
            KeySpec("g", 0x0A), KeySpec("h", 0x0B), KeySpec("j", 0x0D), KeySpec("k", 0x0E),
            KeySpec("l", 0x0F), KeySpec(";", 0x33), KeySpec("'", 0x34),
        ],
        [
            KeySpec("⇧", 0xE1, units: 1.5, modifier: true),
            KeySpec("z", 0x1D), KeySpec("x", 0x1B), KeySpec("c", 0x06), KeySpec("v", 0x19),
            KeySpec("b", 0x05), KeySpec("n", 0x11), KeySpec("m", 0x10),
            KeySpec(",", 0x36), KeySpec(".", 0x37), KeySpec("/", 0x38),
            KeySpec("⇧", 0xE1, units: 1.5, modifier: true),
        ],
        [
            KeySpec("⌃", 0xE0, units: 1.2, modifier: true),
            KeySpec("⌥", 0xE2, units: 1.2, modifier: true),
            KeySpec("⌘", 0xE3, units: 1.2, modifier: true),
            KeySpec("space", 0x2C, units: 5),
            KeySpec("←", 0x50), KeySpec("↑", 0x52), KeySpec("↓", 0x51), KeySpec("→", 0x4F),
        ],
    ]

    private var gap: CGFloat { compact ? 4 : 5 }
    private var keyHeight: CGFloat { compact ? 32 : 38 }
    private var utilityHeight: CGFloat { compact ? 26 : 30 }

    var body: some View {
        GeometryReader { proxy in
            let inset: CGFloat = compact ? 5 : 7
            let width = max(proxy.size.width - inset * 2, 1)
            VStack(spacing: gap) {
                HStack(spacing: gap) {
                    KeyButton(
                        key: KeySpec("esc", 0x29),
                        model: model,
                        width: (width - gap) / 2,
                        height: utilityHeight,
                        compact: compact,
                        utility: true
                    )
                    KeyButton(
                        key: KeySpec("tab", 0x2B),
                        model: model,
                        width: (width - gap) / 2,
                        height: utilityHeight,
                        compact: compact,
                        utility: true
                    )
                }
                ForEach(Array(Self.rows.enumerated()), id: \.offset) { _, row in
                    KeyRow(row: row, model: model, width: width, height: keyHeight, compact: compact)
                }
            }
            .padding(.horizontal, inset)
            .padding(.top, compact ? 4 : 6)
            .padding(.bottom, compact ? 4 : 6)
        }
        .background(MeshTheme.ink)
        .overlay(alignment: .top) {
            Rectangle()
                .fill(MeshTheme.hairline)
                .frame(height: 0.8)
        }
    }
}

private struct KeyRow: View {
    let row: [KeySpec]
    @ObservedObject var model: RemoteInputModel
    let width: CGFloat
    let height: CGFloat
    let compact: Bool

    var body: some View {
        let spacing: CGFloat = compact ? 4 : 5
        let total = row.reduce(0) { $0 + $1.units }
        let unit = max(1, (width - spacing * CGFloat(row.count - 1)) / total)
        HStack(spacing: spacing) {
            ForEach(Array(row.enumerated()), id: \.offset) { _, key in
                KeyButton(
                    key: key,
                    model: model,
                    width: unit * key.units,
                    height: height,
                    compact: compact
                )
            }
        }
    }
}

private struct KeyButton: View {
    let key: KeySpec
    @ObservedObject var model: RemoteInputModel
    let width: CGFloat
    let height: CGFloat
    let compact: Bool
    var utility = false
    @State private var pressed = false
    @State private var repeatTask: Task<Void, Never>?

    private var repeats: Bool {
        !key.modifier && !utility && [0x2A, 0x50, 0x52, 0x51, 0x4F].contains(key.usage)
    }

    private var armed: Bool {
        key.modifier && model.armed.contains(key.usage)
    }

    var body: some View {
        Text(key.label)
            .font(font)
            .frame(width: width, height: height)
            .background(background)
            .foregroundStyle(armed ? MeshTheme.ink : MeshTheme.text)
            .clipShape(RoundedRectangle(cornerRadius: utility ? 8 : 9, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: utility ? 8 : 9, style: .continuous)
                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.6)
            )
            .scaleEffect(pressed ? 0.93 : 1)
            .opacity(pressed ? 0.78 : 1)
            .animation(.easeOut(duration: 0.08), value: pressed)
            .contentShape(RoundedRectangle(cornerRadius: utility ? 8 : 9, style: .continuous))
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in
                        guard !pressed else { return }
                        pressed = true
                        if repeats {
                            model.tapKey(key.usage)
                            startRepeat()
                        }
                    }
                    .onEnded { _ in
                        guard pressed else { return }
                        pressed = false
                        stopRepeat()
                        if !repeats {
                            if key.modifier {
                                model.toggleModifier(key.usage)
                            } else {
                                model.tapKey(key.usage)
                            }
                        }
                    }
            )
            .accessibilityLabel(accessibilityLabel)
            .accessibilityAddTraits(armed ? .isSelected : [])
            .onDisappear { stopRepeat() }
    }

    private var font: Font {
        if utility {
            return .system(size: compact ? 10 : 11.5, weight: .semibold)
        }
        if key.label.count > 1 {
            return .system(size: compact ? 11.5 : 13.5, weight: .medium)
        }
        return .system(size: compact ? 15 : 16.5, weight: .medium, design: .monospaced)
    }

    private var background: Color {
        if armed {
            return MeshTheme.ion
        }
        if key.modifier || utility {
            return MeshTheme.panel.opacity(0.95)
        }
        return MeshTheme.plateTop.opacity(0.95)
    }

    private var accessibilityLabel: String {
        if utility {
            return key.label == "esc" ? "Escape" : "Tab"
        }
        switch key.label {
        case "⌫": return "Delete"
        case "↩": return "Return"
        case "⇧": return "Shift"
        case "⌃": return "Control"
        case "⌥": return "Option"
        case "⌘": return "Command"
        case "←": return "Left arrow"
        case "↑": return "Up arrow"
        case "↓": return "Down arrow"
        case "→": return "Right arrow"
        case "space": return "Space"
        default: return key.label
        }
    }

    private func startRepeat() {
        repeatTask?.cancel()
        repeatTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 380_000_000)
            while !Task.isCancelled {
                model.tapKey(key.usage, feedback: false)
                try? await Task.sleep(nanoseconds: 75_000_000)
            }
        }
    }

    private func stopRepeat() {
        repeatTask?.cancel()
        repeatTask = nil
    }
}
