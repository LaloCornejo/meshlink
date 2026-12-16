import AppKit
import Combine
import SwiftUI

struct RootView: View {
    @EnvironmentObject private var model: AppModel

    private let margin: CGFloat = 12
    private let gap: CGFloat = 10
    private let titleHeight: CGFloat = 52
    private let statusHeight: CGFloat = 30
    private let cardRadius: CGFloat = 20
    private let sidebarWidth: CGFloat = 238
    private let inspectorWidth: CGFloat = 264

    private var panelTop: CGFloat { margin + titleHeight + gap }
    private var panelBottom: CGFloat { margin + statusHeight + gap }

    var body: some View {
        let showInspector = !model.rightSidebarCollapsed

        GeometryReader { proxy in
            let panelHeight = max(proxy.size.height - panelTop - panelBottom, 120)
            let barWidth = max(proxy.size.width - margin * 2, 200)

            ZStack(alignment: .topLeading) {
                Theme.ink.ignoresSafeArea()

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
                .frame(width: proxy.size.width, height: proxy.size.height)
                .zIndex(0)

                HeaderView()
                    .frame(width: barWidth, height: titleHeight)
                    .offset(x: margin, y: margin)
                    .zIndex(2)

                if !model.leftSidebarCollapsed {
                    SidebarView()
                        .frame(width: sidebarWidth, height: panelHeight)
                        .clipShape(RoundedRectangle(cornerRadius: cardRadius, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: cardRadius, style: .continuous)
                                .strokeBorder(Theme.hairline, lineWidth: 1)
                        )
                        .shadow(color: .black.opacity(0.36), radius: 28, x: 0, y: 10)
                        .offset(x: margin, y: panelTop)
                        .transition(.move(edge: .leading).combined(with: .opacity))
                        .zIndex(1)
                }

                if showInspector {
                    InspectorView()
                        .frame(width: inspectorWidth, height: panelHeight)
                        .clipShape(RoundedRectangle(cornerRadius: cardRadius, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: cardRadius, style: .continuous)
                                .strokeBorder(Theme.hairline, lineWidth: 1)
                        )
                        .shadow(color: .black.opacity(0.36), radius: 28, x: 0, y: 10)
                        .offset(x: proxy.size.width - margin - inspectorWidth, y: panelTop)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                        .zIndex(1)
                }

                StatusBarView()
                    .frame(width: barWidth, height: statusHeight)
                    .offset(x: margin, y: proxy.size.height - margin - statusHeight)
                    .zIndex(2)

                if model.leftSidebarCollapsed {
                    floatingPaneButton(
                        "sidebar.left",
                        label: "Sidebar",
                        help: "Show left sidebar"
                    ) {
                        model.toggleLeftSidebar()
                    }
                    .offset(x: margin, y: proxy.size.height - panelBottom - 27)
                    .zIndex(2)
                }

                if model.rightSidebarCollapsed {
                    floatingPaneButton(
                        "sidebar.right",
                        label: "Inspector",
                        help: "Show right sidebar"
                    ) {
                        model.toggleRightSidebar()
                    }
                    .frame(width: barWidth, alignment: .trailing)
                    .offset(x: margin, y: proxy.size.height - panelBottom - 27)
                    .zIndex(2)
                }
            }
            .frame(width: proxy.size.width, height: proxy.size.height, alignment: .topLeading)
            .animation(.easeInOut(duration: 0.22), value: model.leftSidebarCollapsed)
            .animation(.easeInOut(duration: 0.22), value: model.rightSidebarCollapsed)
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
        .padding(.leading, 78)
        .padding(.trailing, 12)
        .frame(height: 52)
        .background(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .fill(Theme.panel.opacity(0.95))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .strokeBorder(Theme.hairline, lineWidth: 1)
        )
        .shadow(color: .black.opacity(0.32), radius: 18, x: 0, y: 5)
        .overlay(alignment: .leading) {
            WindowDragArea()
                .frame(width: 180, height: 52)
                .padding(.leading, 78)
        }
        .background(WindowConfigurator())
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
        .padding(.horizontal, 16)
        .frame(height: 30)
        .background(
            RoundedRectangle(cornerRadius: 15, style: .continuous)
                .fill(Theme.panel.opacity(0.95))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 15, style: .continuous)
                .strokeBorder(Theme.hairline, lineWidth: 1)
        )
        .shadow(color: .black.opacity(0.25), radius: 14, x: 0, y: 4)
    }
}
