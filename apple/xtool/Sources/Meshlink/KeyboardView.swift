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

    var body: some View {
        VStack(spacing: compact ? 4 : 6) {
            ForEach(Array(Self.rows.enumerated()), id: \.offset) { _, row in
                KeyRow(row: row, model: model, compact: compact)
            }
        }
        .padding(compact ? 6 : 8)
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
    var compact = false

    var body: some View {
        GeometryReader { proxy in
            let spacing: CGFloat = 5
            let total = row.reduce(0) { $0 + $1.units }
            let unit = max(1, (proxy.size.width - spacing * CGFloat(row.count - 1)) / total)
            HStack(spacing: spacing) {
                ForEach(row) { key in
                    Button {
                        if key.modifier {
                            model.toggleModifier(key.usage)
                        } else {
                            model.tapKey(key.usage)
                        }
                    } label: {
                        Text(key.label)
                            .font(
                                .system(
                                    size: key.label.count > 1 ? (compact ? 11.5 : 13) : (compact ? 15 : 17),
                                    weight: .medium,
                                    design: key.label.count > 1 ? .default : .monospaced
                                )
                            )
                            .frame(width: unit * key.units, height: compact ? 36 : 44)
                            .background(background(for: key))
                            .foregroundStyle(
                                key.modifier && model.armed.contains(key.usage)
                                    ? MeshTheme.ink
                                    : MeshTheme.text
                            )
                            .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 9, style: .continuous)
                                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.6)
                            )
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(accessibilityLabel(for: key.label))
                    .accessibilityAddTraits(
                        key.modifier && model.armed.contains(key.usage) ? .isSelected : []
                    )
                }
            }
        }
        .frame(height: compact ? 36 : 44)
    }

    private func accessibilityLabel(for label: String) -> String {
        switch label {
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
        default: return label
        }
    }

    private func background(for key: KeySpec) -> Color {
        if key.modifier && model.armed.contains(key.usage) {
            return MeshTheme.ion
        }
        if key.modifier {
            return MeshTheme.panel.opacity(0.95)
        }
        return MeshTheme.plateTop.opacity(0.95)
    }
}
