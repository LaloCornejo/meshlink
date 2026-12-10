import SwiftUI

struct InspectorView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let plate = model.selectedPlate {
                MicroLabel("Screen")
                    .padding(.top, 26)

                Text(plate.name)
                    .font(.display(21))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .padding(.top, 7)

                HStack(spacing: 7) {
                    Text(plate.platform.label.uppercased())
                        .font(.micro())
                        .tracking(1.1)
                    Text("·")
                    Text("\(plate.screenWidth) × \(plate.screenHeight)")
                        .font(.mono(9.5))
                }
                .foregroundStyle(Theme.faint)
                .padding(.top, 5)

                Hairline()
                    .padding(.vertical, 20)

                MicroLabel("Bridge")
                bridgeRow(plate)
                    .padding(.top, 9)

                Hairline()
                    .padding(.vertical, 20)

                MicroLabel("Input")
                    .padding(.bottom, 4)

                toggle("Carry pointer", id: plate.id, keyPath: \.carriesPointer)
                toggle("Carry keyboard", id: plate.id, keyPath: \.carriesKeyboard)

                if let address = plate.address {
                    Hairline()
                        .padding(.vertical, 20)
                    MicroLabel("Target")
                    Text(address)
                        .font(.mono(9))
                        .foregroundStyle(Theme.muted)
                        .lineLimit(1)
                        .padding(.top, 7)
                }
            } else {
                MicroLabel("Screen")
                    .padding(.top, 26)
                Text("Select a screen.")
                    .font(.system(size: 12))
                    .foregroundStyle(Theme.muted)
                    .padding(.top, 8)
            }

            Spacer(minLength: 20)
        }
        .padding(.horizontal, 22)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.panel)
    }

    @ViewBuilder
    private func bridgeRow(_ plate: Plate) -> some View {
        if
            let bridge = model.bridge(for: plate.id),
            let neighbor = model.plates.first(where: { $0.id == bridge.other(than: plate.id) })
        {
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                Text(bridge.edge(for: plate.id).label)
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundStyle(Theme.ion)
                Text("to")
                    .font(.system(size: 11.5))
                    .foregroundStyle(Theme.faint)
                Text(neighbor.name)
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
            }
        } else {
            Text("No bridge. Dock this screen against another edge.")
                .font(.system(size: 11.5))
                .foregroundStyle(Theme.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func toggle(_ title: String, id: String, keyPath: WritableKeyPath<Plate, Bool>) -> some View {
        Toggle(title, isOn: model.binding(for: id, keyPath: keyPath))
            .toggleStyle(.switch)
            .controlSize(.mini)
            .tint(Theme.ion)
            .font(.system(size: 11.5))
            .foregroundStyle(Theme.muted)
            .padding(.vertical, 3)
    }
}
