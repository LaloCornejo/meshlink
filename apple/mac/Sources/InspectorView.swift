import SwiftUI

struct InspectorView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let plate = model.selectedPlate {
                paneHeader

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

                if model.target(for: plate) != nil {
                    Hairline()
                        .padding(.vertical, 20)

                    MicroLabel("Edge")
                    edgeControls(plate)
                        .padding(.top, 9)

                    Hairline()
                        .padding(.vertical, 20)

                    MicroLabel("Clipboard")
                    HStack(spacing: 8) {
                        edgeButton("Send", filled: false) {
                            model.sendClipboard()
                        }
                        edgeButton("Receive", filled: false) {
                            model.fetchClipboard()
                        }
                    }
                    .padding(.top, 9)
                    if let notice = model.clipboardNotice {
                        Text(notice)
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.faint)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 5)
                    }

                    Hairline()
                        .padding(.vertical, 20)

                    MicroLabel("Files")
                    edgeButton("Send file", filled: false) {
                        model.sendFile()
                    }
                    .padding(.top, 9)
                    if let notice = model.fileNotice {
                        Text(notice)
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.faint)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 5)
                    }

                    Hairline()
                        .padding(.vertical, 20)

                    MicroLabel("Screen")
                    edgeButton(model.screenOpen ? "Hide screen" : "Show screen", filled: false) {
                        if model.screenOpen {
                            model.closeScreen()
                        } else {
                            model.openScreen()
                        }
                    }
                    .padding(.top, 9)
                    if model.edgeState != .live {
                        Text("Start edge control first.")
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.faint)
                            .padding(.top, 5)
                    }
                }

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
                paneHeader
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

    @ViewBuilder
    private func edgeControls(_ plate: Plate) -> some View {
        if let side = model.edgeSide(for: plate) {
            if model.edgePlateID == plate.id {
                switch model.edgeState {
                case .connecting:
                    HStack(spacing: 7) {
                        ProgressView().controlSize(.small)
                        Text("Connecting")
                            .font(.system(size: 11))
                            .foregroundStyle(Theme.muted)
                    }
                case .live:
                    HStack(spacing: 7) {
                        Circle().fill(Theme.ion).frame(width: 5, height: 5)
                        Text("Edge live")
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(Theme.text)
                    }
                    edgeButton("Stop edge control", filled: false) {
                        model.stopEdge()
                    }
                    if let notice = model.edgeNotice {
                        Text(notice)
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.coral)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        Text(edgeHint(side))
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.faint)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                case .failed:
                    if let notice = model.edgeNotice {
                        Text(notice)
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.coral)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    edgeButton("Try again", filled: true) {
                        model.startEdge(for: plate)
                    }
                case .idle:
                    edgeButton("Start edge control", filled: true) {
                        model.startEdge(for: plate)
                    }
                }
            } else {
                edgeButton("Start edge control", filled: true) {
                    model.startEdge(for: plate)
                }
            }

            Text(edgeHint(side))
                .font(.system(size: 10))
                .foregroundStyle(Theme.faint)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 2)
        } else {
            Text("Dock this screen flush against the Mac to form a bridge.")
                .font(.system(size: 11))
                .foregroundStyle(Theme.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var paneHeader: some View {
        HStack(spacing: 8) {
            MicroLabel("Screen")
            Spacer()
            Button {
                model.toggleRightSidebar()
            } label: {
                Image(systemName: "sidebar.right")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(Theme.faint)
                    .frame(width: 20, height: 20)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Hide right sidebar")
        }
        .padding(.top, 26)
    }

    private func edgeHint(_ side: ScreenEdge) -> String {
        switch side {
        case .right: "Move right into the PC. Move left to return."
        case .left: "Move left into the PC. Move right to return."
        case .top: "Move up into the PC. Move down to return."
        case .bottom: "Move down into the PC. Move up to return."
        }
    }

    private func edgeButton(_ title: String, filled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(filled ? Theme.ink : Theme.muted)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 7)
                .background {
                    if filled {
                        Capsule().fill(Theme.ion)
                    } else {
                        Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                    }
                }
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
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
