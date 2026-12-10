import MeshlinkKit
import SwiftUI

/// Keeps the pushed screen alive across reconnects. A new RemoteSession gets a
/// fresh RemoteView and input model, so a dead channel never lingers.
struct RemoteScreen: View {
    @ObservedObject var controller: SessionController
    let identity: Identity
    let peer: PeerRecord

    var body: some View {
        Group {
            if let remote = controller.remote {
                RemoteView(remote: remote) {
                    reconnect()
                }
                .id(remote.id)
            } else {
                placeholder
            }
        }
        .background(Color(red: 0.03, green: 0.04, blue: 0.06).ignoresSafeArea())
    }

    @ViewBuilder
    private var placeholder: some View {
        switch controller.state {
        case .failed(let message):
            VStack(spacing: 14) {
                Image(systemName: "wifi.exclamationmark")
                    .font(.system(size: 34, weight: .light))
                    .foregroundStyle(.orange)
                Text("Reconnect failed")
                    .font(.headline)
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 28)
                Button("Try again") {
                    reconnect()
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)
            }
        default:
            VStack(spacing: 12) {
                ProgressView()
                Text("Reconnecting…")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func reconnect() {
        controller.reconnect(identity: identity, peer: peer)
    }
}
