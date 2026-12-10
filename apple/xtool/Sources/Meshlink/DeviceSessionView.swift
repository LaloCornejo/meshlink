import MeshlinkKit
import SwiftUI

struct DeviceSessionView: View {
    let peer: PeerRecord
    let identity: Identity

    @StateObject private var session = SessionController()

    var body: some View {
        ZStack {
            Color(red: 0.03, green: 0.04, blue: 0.06).ignoresSafeArea()
            RadialGradient(
                colors: [.meshAccent.opacity(0.13), .clear],
                center: .top,
                startRadius: 0,
                endRadius: 420
            )
            .ignoresSafeArea()

            ScrollView {
                VStack(spacing: 22) {
                    hero
                    infoCard
                    sessionLogCard
                }
                .padding(.horizontal, 20)
                .padding(.top, 14)
                .padding(.bottom, 28)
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
                    .foregroundStyle(Color.meshAccent)
                    .accessibilityLabel("Disconnect")
                }
            }
        }
        .navigationTitle("Connection")
        .navigationBarTitleDisplayMode(.inline)
    }

    private var hero: some View {
        VStack(spacing: 14) {
            ZStack {
                Circle()
                    .fill(Color.meshAccent.opacity(0.16))
                    .frame(width: 170, height: 170)
                    .blur(radius: 36)

                Image(systemName: DeviceGlyph.symbol(for: peer.name))
                    .font(.system(size: 40, weight: .light))
                    .foregroundStyle(Color.meshAccent)
                    .frame(width: 98, height: 98)
                    .glassEffect(
                        .regular.tint(.meshAccent.opacity(0.10)),
                        in: Circle()
                    )
                    .overlay(
                        Circle().strokeBorder(.white.opacity(0.10), lineWidth: 0.5)
                    )
            }

            Text(peer.name)
                .font(.title2.weight(.semibold))

            statusPill

            if case .failed(let message) = session.state {
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(.orange)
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
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .glassEffect(.regular, in: Capsule())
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
        .glassEffect(
            .regular.tint(.white.opacity(0.035)),
            in: RoundedRectangle(cornerRadius: 22, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .strokeBorder(.white.opacity(0.07), lineWidth: 0.5)
        )
    }

    private var rowRule: some View {
        Rectangle()
            .fill(.white.opacity(0.07))
            .frame(height: 0.5)
    }

    private func infoRow(_ label: String, _ value: String, mono: Bool) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            Text(label.uppercased())
                .font(.system(size: 9, weight: .semibold))
                .tracking(1.2)
                .foregroundStyle(.tertiary)
                .frame(width: 66, alignment: .leading)
            Text(value)
                .font(
                    mono
                        ? .system(size: 12, design: .monospaced)
                        : .system(size: 12.5)
                )
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 0)
        }
        .padding(.vertical, 13)
    }

    private var sessionLogCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 7) {
                Text("SESSION LOG")
                    .font(.system(size: 9, weight: .semibold))
                    .tracking(1.2)
                    .foregroundStyle(.tertiary)
                Spacer()
                Circle()
                    .fill(statusColor)
                    .frame(width: 5, height: 5)
                Text("\(session.log.count)")
                    .font(.system(size: 9, design: .monospaced))
                    .foregroundStyle(.tertiary)
            }

            if session.log.isEmpty {
                Text("No events yet.")
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(.tertiary)
            } else {
                VStack(alignment: .leading, spacing: 7) {
                    ForEach(session.log.suffix(6)) { entry in
                        HStack(alignment: .top, spacing: 10) {
                            Text(Self.logTime.string(from: entry.date))
                                .font(.system(size: 9, design: .monospaced))
                                .foregroundStyle(.tertiary)
                            Text(entry.text)
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            }
        }
        .padding(16)
        .glassEffect(
            .regular.tint(.white.opacity(0.025)),
            in: RoundedRectangle(cornerRadius: 22, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .strokeBorder(.white.opacity(0.07), lineWidth: 0.5)
        )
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
            .font(.system(size: 9))
            .foregroundStyle(.tertiary)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .padding(.horizontal, 20)
        .padding(.top, 14)
        .padding(.bottom, 4)
        .background(
            LinearGradient(
                colors: [
                    Color(red: 0.03, green: 0.04, blue: 0.06).opacity(0),
                    Color(red: 0.03, green: 0.04, blue: 0.06).opacity(0.96),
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
        case .idle: .secondary
        case .connecting: .meshAccent
        case .authenticated: .green
        case .failed: .orange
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
