import SwiftUI

struct SidebarView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 8) {
                    MicroLabel("This Mac")
                    Spacer()
                    Button {
                        model.toggleLeftSidebar()
                    } label: {
                        Image(systemName: "sidebar.left")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(Theme.faint)
                            .frame(width: 20, height: 20)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help("Hide left sidebar")
                }
                Text(model.localName)
                    .font(.display(20))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    Circle()
                        .fill(statusColor)
                        .frame(width: 5, height: 5)
                    Text(statusText)
                        .font(.system(size: 11))
                        .foregroundStyle(Theme.muted)
                }
                if case .failed(let message) = model.targetState {
                    Text(message)
                        .font(.system(size: 9.5))
                        .foregroundStyle(Theme.coral)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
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

            if !model.pairedPeers.isEmpty {
                MicroLabel("Paired")
                    .padding(.horizontal, 20)
                    .padding(.top, 24)

                VStack(spacing: 2) {
                    ForEach(model.pairedPeers) { peer in
                        peerRow(peer)
                    }
                }
                .padding(.top, 8)
                .padding(.horizontal, 10)
            }

            Spacer(minLength: 16)

            VStack(alignment: .leading, spacing: 8) {
                MicroLabel("Startup")
                Toggle("Launch at login", isOn: Binding(
                    get: { model.launchAtLogin },
                    set: { model.setLaunchAtLogin($0) }
                ))
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(Theme.ion)
                .font(.system(size: 11.5))
                .foregroundStyle(Theme.muted)
                if let notice = model.startupNotice {
                    Text(notice)
                        .font(.system(size: 9.5))
                        .foregroundStyle(Theme.coral)
                        .lineLimit(2)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 14)

            VStack(alignment: .leading, spacing: 10) {
                MicroLabel("Permissions")
                permission("Accessibility", granted: model.accessibility) {
                    model.requestAccessibility()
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

    private var statusText: String {
        switch model.targetState {
        case .live: "Target live"
        case .starting: "Starting target"
        case .failed: "Target offline"
        case .stopped: "Target stopped"
        }
    }

    private var statusColor: Color {
        switch model.targetState {
        case .live: Theme.ion
        case .starting: Theme.amber
        case .failed: Theme.coral
        case .stopped: Theme.faint
        }
    }

    private func peerRow(_ peer: StoredPeer) -> some View {
        let online = model.onlinePeers.contains(peer.deviceID)
        let platform = DevicePlatform.inferred(from: peer.name)
        return HStack(spacing: 10) {
            Image(systemName: platform.symbol)
                .font(.system(size: 12))
                .foregroundStyle(online ? Theme.ion : Theme.muted)
                .frame(width: 17)

            Text(peer.name)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundStyle(Theme.text)
                .lineLimit(1)

            Spacer(minLength: 4)

            Text(online ? "online" : "paired")
                .font(.system(size: 9.5))
                .foregroundStyle(Theme.faint)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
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
