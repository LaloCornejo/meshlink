import MeshlinkKit
import SwiftUI

struct DeviceSessionView: View {
    let peer: PeerRecord
    let identity: Identity

    @StateObject private var session = SessionController()

    var body: some View {
        ZStack {
            MeshStarfield()

            ScrollView {
                VStack(spacing: 14) {
                    hero
                        .padding(.top, 8)
                    infoCard
                    sessionLogCard
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 24)
            }
        }
        .safeAreaInset(edge: .bottom) {
            bottomBar
        }
        .toolbar {
            if session.remote != nil {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        session.disconnect()
                    } label: {
                        Image(systemName: "power")
                    }
                    .foregroundStyle(MeshTheme.coral)
                    .accessibilityLabel("Disconnect")
                }
            }
            ToolbarItem(placement: .principal) {
                Text("Connection")
                    .font(.meshDisplay(17))
                    .foregroundStyle(MeshTheme.text)
            }
        }
        .toolbar(.visible, for: .navigationBar)
        .toolbarBackground(.hidden, for: .navigationBar)
        .navigationBarTitleDisplayMode(.inline)
    }

    private var hero: some View {
        VStack(spacing: 14) {
            ZStack {
                Circle()
                    .fill(MeshTheme.ion.opacity(0.16))
                    .frame(width: 170, height: 170)
                    .blur(radius: 38)

                Image(systemName: DeviceGlyph.symbol(for: peer.name))
                    .accessibilityHidden(true)
                    .font(.system(size: 38, weight: .light))
                    .foregroundStyle(MeshTheme.ion)
                    .frame(width: 96, height: 96)
                    .glassEffect(
                        .regular.tint(MeshTheme.panel.opacity(0.82)),
                        in: Circle()
                    )
                    .overlay(
                        Circle().strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                    )
                    .shadow(color: .black.opacity(0.35), radius: 16, y: 8)
            }

            Text(peer.name)
                .font(.meshDisplay(25))
                .foregroundStyle(MeshTheme.text)

            statusPill

            if case .failed(let message) = session.state {
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(MeshTheme.coral)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 16)
            }
        }
        .padding(.top, 4)
    }

    private var statusPill: some View {
        HStack(spacing: 7) {
            switch session.state {
            case .connecting:
                ProgressView()
                    .controlSize(.mini)
            case .idle, .authenticated, .failed:
                Circle()
                    .fill(statusColor)
                    .frame(width: 6, height: 6)
            }

            Text(statusText)
                .font(.system(size: 11.5, weight: .medium))
                .foregroundStyle(MeshTheme.muted)
        }
        .padding(.horizontal, 13)
        .padding(.vertical, 7)
        .meshCapsule()
    }

    private var infoCard: some View {
        VStack(spacing: 0) {
            infoRow("Host", "\(peer.host):\(peer.port)", mono: true)
            rowRule
            infoRow("Device ID", peer.deviceID, mono: true)
            rowRule
            infoRow(
                "Paired",
                peer.pairedAt.formatted(date: .abbreviated, time: .omitted),
                mono: false
            )
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 4)
        .meshPanel(radius: 22)
    }

    private var rowRule: some View {
        Rectangle()
            .fill(MeshTheme.hairline)
            .frame(height: 0.8)
    }

    private func infoRow(_ label: String, _ value: String, mono: Bool) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            MeshMicro(label)
                .frame(width: 66, alignment: .leading)
            Text(value)
                .font(mono ? .meshMono(11) : .system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 0)
        }
        .padding(.vertical, 13)
    }

    private var sessionLogCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 7) {
                MeshMicro("Session log")
                Spacer()
                Circle()
                    .fill(statusColor)
                    .frame(width: 5, height: 5)
                Text("\(session.log.count)")
                    .font(.meshMono(9))
                    .foregroundStyle(MeshTheme.faint)
            }

            if session.log.isEmpty {
                Text("No events yet.")
                    .font(.meshMono(10.5))
                    .foregroundStyle(MeshTheme.muted)
            } else {
                VStack(alignment: .leading, spacing: 7) {
                    ForEach(session.log.suffix(6)) { entry in
                        HStack(alignment: .top, spacing: 10) {
                            Text(Self.logTime.string(from: entry.date))
                                .font(.meshMono(9))
                                .foregroundStyle(MeshTheme.faint)
                            Text(entry.text)
                                .font(.meshMono(10.5))
                                .foregroundStyle(MeshTheme.muted)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            }
        }
        .padding(16)
        .meshPanel(radius: 22)
    }

    private static let logTime: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateFormat = "HH:mm:ss"
        return formatter
    }()

    private var bottomBar: some View {
        VStack(spacing: 7) {
            if session.remote != nil {
                NavigationLink {
                    RemoteScreen(controller: session, identity: identity, peer: peer)
                } label: {
                    Label("Open remote", systemImage: "arrow.up.right")
                        .font(.system(size: 14, weight: .semibold))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)
                .controlSize(.large)
            } else {
                Button {
                    session.connect(identity: identity, peer: peer)
                } label: {
                    Label(buttonTitle, systemImage: buttonIcon)
                        .font(.system(size: 14, weight: .semibold))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)
                .controlSize(.large)
                .disabled(isBusy)
            }

            Label(
                "Sealed end to end · X25519 · ChaCha20-Poly1305",
                systemImage: "lock.shield"
            )
            .font(.system(size: 10))
            .foregroundStyle(MeshTheme.muted)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .padding(.horizontal, 16)
        .padding(.top, 14)
        .padding(.bottom, 4)
        .background(
            LinearGradient(
                colors: [
                    MeshTheme.ink.opacity(0),
                    MeshTheme.ink.opacity(0.96),
                ],
                startPoint: .top,
                endPoint: .bottom
            )
            .ignoresSafeArea()
        )
    }

    private var buttonIcon: String {
        switch session.state {
        case .authenticated, .failed:
            return "arrow.clockwise"
        default:
            return "link"
        }
    }

    private var isBusy: Bool {
        if case .connecting = session.state { return true }
        return false
    }

    private var buttonTitle: String {
        switch session.state {
        case .authenticated:
            return "Reconnect"
        case .failed:
            return "Try again"
        default:
            return "Connect"
        }
    }

    private var statusColor: Color {
        switch session.state {
        case .idle: MeshTheme.faint
        case .connecting: MeshTheme.amber
        case .authenticated: MeshTheme.ion
        case .failed: MeshTheme.coral
        }
    }

    private var statusText: String {
        switch session.state {
        case .idle: "Ready to authenticate"
        case .connecting: "Authenticating"
        case .authenticated: "Sealed session"
        case .failed: "Connection failed"
        }
    }
}
