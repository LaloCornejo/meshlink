import SwiftUI

struct SidebarView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 7) {
                MicroLabel("This Mac")
                Text(model.localName)
                    .font(.display(20))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    Circle()
                        .fill(Theme.ion)
                        .frame(width: 5, height: 5)
                    Text("Discovery on")
                        .font(.system(size: 11))
                        .foregroundStyle(Theme.muted)
                }
                Text(model.fingerprint)
                    .font(.mono(9))
                    .foregroundStyle(Theme.faint)
                    .lineLimit(1)
            }
            .padding(.horizontal, 20)
            .padding(.top, 26)

            Hairline()
                .padding(.vertical, 22)
                .padding(.horizontal, 20)

            MicroLabel("Devices")
                .padding(.horizontal, 20)

            VStack(spacing: 2) {
                ForEach(model.plates) { plate in
                    Button {
                        model.selectedID = plate.id
                    } label: {
                        row(plate)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.top, 8)
            .padding(.horizontal, 10)

            Spacer(minLength: 20)

            VStack(alignment: .leading, spacing: 10) {
                MicroLabel("Permissions")
                permission("Accessibility", granted: model.accessibility) {
                    model.openAccessibility()
                }
                permission("Screen recording", granted: model.screenRecording) {
                    model.openScreenRecording()
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 18)
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.panel)
    }

    private func row(_ plate: Plate) -> some View {
        let selected = model.selectedID == plate.id
        return HStack(spacing: 10) {
            Image(systemName: plate.platform.symbol)
                .font(.system(size: 12, weight: .regular))
                .foregroundStyle(selected ? Theme.ion : Theme.muted)
                .frame(width: 17)

            Text(plate.name)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundStyle(Theme.text)
                .lineLimit(1)

            Spacer(minLength: 4)

            Text(plate.online ? "online" : "idle")
                .font(.system(size: 9.5))
                .foregroundStyle(plate.online ? Theme.faint : Theme.faint.opacity(0.6))
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(
            RoundedRectangle(cornerRadius: 7, style: .continuous)
                .fill(selected ? Color.white.opacity(0.05) : .clear)
        )
        .contentShape(Rectangle())
    }

    private func permission(_ title: String, granted: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Circle()
                    .fill(granted ? Theme.ion : Theme.amber)
                    .frame(width: 5, height: 5)
                Text(title)
                    .font(.system(size: 11))
                    .foregroundStyle(granted ? Theme.muted : Theme.text.opacity(0.85))
                Spacer()
                Text(granted ? "on" : "needed")
                    .font(.system(size: 9.5))
                    .foregroundStyle(Theme.faint)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
