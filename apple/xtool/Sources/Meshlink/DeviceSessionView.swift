import SwiftUI
import MeshlinkKit

struct DeviceSessionView: View {
    let peer: PeerRecord
    let identity: Identity

    @StateObject private var session = SessionController()

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: "rectangle.connected.to.line.below")
                .font(.system(size: 52, weight: .light))
                .foregroundStyle(.cyan)

            Text(peer.name)
                .font(.title2.weight(.semibold))

            Text(peer.deviceID)
                .font(.system(.footnote, design: .monospaced))
                .foregroundStyle(.secondary)

            Text("\(peer.host):\(String(peer.port))")
                .font(.system(.caption, design: .monospaced))
                .foregroundStyle(.tertiary)

            status

            if let remote = session.remote {
                NavigationLink {
                    RemoteView(remote: remote)
                } label: {
                    Text("Open remote")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(.cyan)
                .padding(.horizontal, 32)
            }

            if session.remote == nil {
                Button {
                    session.connect(identity: identity, peer: peer)
                } label: {
                    Text(buttonTitle)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(.cyan)
                .padding(.horizontal, 32)
                .disabled(isBusy)
            } else {
                Button("Disconnect") {
                    session.disconnect()
                }
                .foregroundStyle(.secondary)
            }

            Spacer()
        }
        .padding(.top, 40)
        .padding(20)
        .background(Color(red: 0.03, green: 0.04, blue: 0.06).ignoresSafeArea())
        .navigationTitle("Device")
        .navigationBarTitleDisplayMode(.inline)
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

    @ViewBuilder
    private var status: some View {
        switch session.state {
        case .idle:
            Text("Ready to authenticate.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
        case .connecting:
            HStack(spacing: 8) {
                ProgressView()
                Text("Authenticating…")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        case .authenticated(let milliseconds):
            VStack(spacing: 4) {
                Image(systemName: "checkmark.seal.fill")
                    .foregroundStyle(.green)
                Text("Sealed session")
                    .font(.headline)
                Text(String(format: "%.1f ms round trip", milliseconds))
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        case .failed(let message):
            VStack(spacing: 6) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            .padding(.horizontal, 20)
        }
    }
}
