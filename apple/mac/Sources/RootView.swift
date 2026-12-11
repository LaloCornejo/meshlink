import AppKit
import Combine
import SwiftUI

struct RootView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        GeometryReader { proxy in
            let showInspector = proxy.size.width >= 1060

            VStack(spacing: 0) {
                HeaderView()
                Hairline()

                HStack(spacing: 0) {
                    SidebarView()
                        .frame(width: 238)

                    Rectangle()
                        .fill(Theme.hairline)
                        .frame(width: 1)

                    CanvasPane()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)

                    if showInspector {
                        Rectangle()
                            .fill(Theme.hairline)
                            .frame(width: 1)

                        InspectorView()
                            .frame(width: 264)
                    }
                }
                .frame(maxHeight: .infinity)

                Hairline()
                StatusBarView()
            }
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
        .overlay(alignment: .bottomTrailing) {
            if model.screenOpen {
                RemoteScreenPanel(image: model.screenFrame) {
                    model.closeScreen()
                }
                .padding(24)
            }
        }
    }
}

struct RemoteScreenPanel: View {
    let image: NSImage?
    let onClose: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                MicroLabel("Remote screen")
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(Theme.muted)
                        .frame(width: 22, height: 22)
                        .background(Circle().strokeBorder(Theme.hairline, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            if let image {
                Image(nsImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(width: 640, height: 360)
                    .background(Color.black)
            } else {
                Text("Start edge control and take the pointer to see the PC screen.")
                    .font(.system(size: 11))
                    .foregroundStyle(Theme.faint)
                    .multilineTextAlignment(.center)
                    .frame(width: 640, height: 360)
                    .background(Color.black)
            }
        }
        .frame(width: 640)
        .background(Theme.panel)
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(Theme.hairline, lineWidth: 1)
        )
        .shadow(color: .black.opacity(0.45), radius: 30, y: 14)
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
