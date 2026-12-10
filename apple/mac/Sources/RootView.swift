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
    }
}

struct HeaderView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 11) {
            OrbitalMark()
                .frame(width: 22, height: 22)

            Text("meshlink")
                .font(.display(19))
                .tracking(-0.3)
                .foregroundStyle(Theme.text)

            Spacer()

            Button {
                model.presentPairing()
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "plus")
                        .font(.system(size: 9, weight: .semibold))
                    Text("Pair device")
                        .font(.system(size: 10.5, weight: .medium))
                }
                .foregroundStyle(Theme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(
                    Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                )
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)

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
