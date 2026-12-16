import MeshlinkKit
import SwiftUI

/// Keeps the pushed screen alive across reconnects. A new RemoteSession gets a
/// fresh RemoteView and input model, so a dead channel never lingers.
struct RemoteScreen: View {
    @ObservedObject var controller: SessionController
    let identity: Identity
    let peer: PeerRecord

    var body: some View {
        ZStack {
            MeshStarfield()
            if let remote = controller.remote {
                RemoteView(remote: remote) {
                    reconnect()
                }
                .id(remote.id)
            } else {
                placeholder
            }
        }
    }

    @ViewBuilder
    private var placeholder: some View {
        switch controller.state {
        case .failed(let message):
            VStack(spacing: 14) {
                Image(systemName: "wifi.exclamationmark")
                    .font(.system(size: 34, weight: .light))
                    .foregroundStyle(MeshTheme.coral)
                Text("Reconnect failed")
                    .font(.meshDisplay(21))
                    .foregroundStyle(MeshTheme.text)
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(MeshTheme.muted)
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
                    .foregroundStyle(MeshTheme.muted)
            }
        }
    }

    private func reconnect() {
        controller.reconnect(identity: identity, peer: peer)
    }
}
