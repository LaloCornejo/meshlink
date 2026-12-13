import AppKit
import Combine
import SwiftUI

struct RootView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        let showInspector = !model.rightSidebarCollapsed

        VStack(spacing: 0) {
            HeaderView()
            Hairline()

            HStack(spacing: 0) {
                    if !model.leftSidebarCollapsed {
                        SidebarView()
                            .frame(width: 238)
                            .transition(.move(edge: .leading).combined(with: .opacity))

                        Rectangle()
                            .fill(Theme.hairline)
                            .frame(width: 1)
                            .transition(.opacity)
                    }

                    Group {
                        if model.screenOpen {
                            RemoteScreenCanvas(
                                image: model.screenFrame,
                                displays: model.edgeDisplays,
                                selectedDisplay: model.screenDisplay,
                                onSelectDisplay: { model.selectScreenDisplay($0) }
                            ) {
                                model.closeScreen()
                            }
                        } else {
                            CanvasPane()
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .overlay(alignment: .bottomLeading) {
                        if model.leftSidebarCollapsed {
                            floatingPaneButton(
                                "sidebar.left",
                                label: "Sidebar",
                                help: "Show left sidebar"
                            ) {
                                model.toggleLeftSidebar()
                            }
                            .padding(14)
                        }
                    }
                    .overlay(alignment: .bottomTrailing) {
                        if model.rightSidebarCollapsed {
                            floatingPaneButton(
                                "sidebar.right",
                                label: "Inspector",
                                help: "Show right sidebar"
                            ) {
                                model.toggleRightSidebar()
                            }
                            .padding(14)
                        }
                    }

                    if showInspector {
                        Rectangle()
                            .fill(Theme.hairline)
                            .frame(width: 1)
                            .transition(.opacity)

                        InspectorView()
                            .frame(width: 264)
                            .transition(.move(edge: .trailing).combined(with: .opacity))
                    }
                }
            .frame(maxHeight: .infinity)
            .animation(.easeInOut(duration: 0.22), value: model.leftSidebarCollapsed)
            .animation(.easeInOut(duration: 0.22), value: model.rightSidebarCollapsed)

            Hairline()
            StatusBarView()
        }
        .background(Theme.ink)
        .frame(minWidth: 860, minHeight: 600)
        .onAppear {
            NSApplication.shared.applicationIconImage = NSImage(named: "Brand")
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            model.refreshPermissions()
        }
        .sheet(isPresented: $model.showPairing, onDismiss: { model.dismissPairing() }) {
            if let session = model.pairing {
                PairingView(session: session) {
                    model.showPairing = false
                }
            }
        }
        .sheet(isPresented: $model.showPairComputer, onDismiss: { model.dismissPairComputer() }) {
            if let session = model.pairComputer {
                PairComputerSheet(session: session) {
                    model.showPairComputer = false
                }
            }
        }
    }
}

struct RemoteScreenCanvas: View {
    let image: NSImage?
    let displays: [Plate]
    let selectedDisplay: UInt8
    let onSelectDisplay: (UInt8) -> Void
    let onClose: () -> Void

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Color.black

            if let image {
                Image(nsImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Text("Start edge control and take the pointer to see the PC screen.")
                    .font(.system(size: 11))
                    .foregroundStyle(Theme.faint)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 360)
            }

            if displays.count > 1 {
                HStack(spacing: 5) {
                    ForEach(displays) { plate in
                        let index = UInt8(clamping: Int(plate.displayID ?? 0))
                        Button {
                            onSelectDisplay(index)
                        } label: {
                            Text(label(plate))
                                .font(.system(size: 10, weight: .medium))
                                .foregroundStyle(
                                    index == selectedDisplay ? Theme.ink : Theme.muted
                                )
                                .lineLimit(1)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background {
                                    if index == selectedDisplay {
                                        Capsule().fill(Theme.ion)
                                    } else {
                                        Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                                    }
                                }
                                .contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(18)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }

            Button(action: onClose) {
                HStack(spacing: 5) {
                    Image(systemName: "xmark")
                        .font(.system(size: 9, weight: .semibold))
                    Text("Close")
                        .font(.system(size: 10, weight: .medium))
                }
                .foregroundStyle(Theme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(
                    Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                )
            }
            .buttonStyle(.plain)
            .padding(18)
        }
        .background(Theme.ink)
    }

    private func label(_ plate: Plate) -> String {
        plate.name.components(separatedBy: " · ").last ?? plate.name
    }
}

struct HeaderView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 11) {
            Image("Brand")
                .resizable()
                .interpolation(.high)
                .frame(width: 24, height: 24)
                .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .strokeBorder(Theme.hairline, lineWidth: 0.5)
                )

            Text("meshlink")
                .font(.display(19))
                .tracking(-0.3)
                .foregroundStyle(Theme.text)

            Spacer()

            Menu {
                Button {
                    model.presentPairing()
                } label: {
                    Label("Show this Mac's pairing code", systemImage: "qrcode")
                }
                Button {
                    model.presentPairComputer()
                } label: {
                    Label("Pair with a PC…", systemImage: "desktopcomputer")
                }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "plus")
                        .font(.system(size: 9, weight: .semibold))
                    Text("Pair")
                        .font(.system(size: 10.5, weight: .medium))
                    Image(systemName: "chevron.down")
                        .font(.system(size: 7, weight: .semibold))
                }
                .foregroundStyle(Theme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(
                    Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                )
                .contentShape(Capsule())
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()

            HStack(spacing: 8) {
                Circle()
                    .fill(Theme.ion)
                    .frame(width: 5, height: 5)
                Text("This Mac")
                    .font(.system(size: 10.5, weight: .medium))
                    .foregroundStyle(Theme.muted)
                Text(String(model.fingerprint.prefix(8)))
                    .font(.mono(9))
                    .foregroundStyle(Theme.faint)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(
                Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
            )
        }
        .padding(.leading, 86)
        .padding(.trailing, 22)
        .frame(height: 60)
        .background(Theme.ink)
        .background(WindowConfigurator())
        .overlay(alignment: .leading) {
            WindowDragArea()
                .frame(width: 190, height: 60)
                .padding(.leading, 86)
        }
    }

}

private func floatingPaneButton(
    _ symbol: String,
    label: String,
    help: String,
    action: @escaping () -> Void
) -> some View {
    Button(action: action) {
        HStack(spacing: 5) {
            Image(systemName: symbol)
                .font(.system(size: 10, weight: .semibold))
            Text(label)
                .font(.system(size: 10, weight: .medium))
        }
        .foregroundStyle(Theme.muted)
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(Capsule().fill(Theme.panel.opacity(0.94)))
        .overlay(Capsule().strokeBorder(Theme.hairline, lineWidth: 1))
        .contentShape(Capsule())
    }
    .buttonStyle(.plain)
    .help(help)
}

struct StatusBarView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(model.nearbyCount > 0 ? Theme.ion : Theme.faint)
                .frame(width: 4, height: 4)
            Text("LAN discovery")
                .font(.system(size: 9.5))
                .foregroundStyle(Theme.faint)
            Text("·")
                .font(.system(size: 9.5))
                .foregroundStyle(Theme.faint.opacity(0.6))
            Text("\(model.nearbyCount) nearby")
                .font(.mono(9))
                .foregroundStyle(Theme.faint)

            Spacer()

            Text("layout saved")
                .font(.system(size: 9.5))
                .foregroundStyle(Theme.faint)
            Text("·")
                .font(.system(size: 9.5))
                .foregroundStyle(Theme.faint.opacity(0.6))
            Text("v0.1")
                .font(.mono(9))
                .foregroundStyle(Theme.faint)
        }
        .padding(.horizontal, 18)
        .frame(height: 30)
        .background(Theme.ink)
    }
}
