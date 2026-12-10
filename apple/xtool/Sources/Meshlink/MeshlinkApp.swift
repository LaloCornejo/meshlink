import SwiftUI
import MeshlinkKit

@main
struct MeshlinkApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
                .preferredColorScheme(.dark)
        }
    }
}

struct RootView: View {
    @State private var peers: [PeerRecord] = PeerStore.load()
    @State private var identity: Identity?
    @State private var setupError: String?
    @State private var pairing = false
    @State private var incomingLink: String?

    var body: some View {
        NavigationStack {
            ZStack {
                Color(red: 0.03, green: 0.04, blue: 0.06).ignoresSafeArea()
                if peers.isEmpty {
                    emptyState
                } else {
                    deviceList
                }
            }
            .navigationTitle("meshlink")
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        pairing = true
                    } label: {
                        Image(systemName: "plus")
                    }
                    .disabled(identity == nil)
                }
            }
            .sheet(isPresented: $pairing) {
                if let identity {
                    PairingView(identity: identity, initialLink: incomingLink) { _ in
                        peers = PeerStore.load()
                        pairing = false
                    }
                    .onDisappear { incomingLink = nil }
                }
            }
            .onOpenURL { url in
                incomingLink = url.absoluteString
                pairing = true
            }
        }
        .task {
            loadIdentity()
        }
    }

    private var emptyState: some View {
        VStack(spacing: 18) {
            Image(systemName: "point.3.connected.trianglepath.dotted")
                .font(.system(size: 54, weight: .light))
                .foregroundStyle(Color.meshAccent)
            Text("No devices yet")
                .font(.title2.weight(.semibold))
            Text("Pair a Mac or PC to use this phone as a trackpad and keyboard.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 36)
            if let setupError {
                Text(setupError)
                    .font(.footnote)
                    .foregroundStyle(.red)
            }
            Button {
                pairing = true
            } label: {
                Label("Pair a device", systemImage: "qrcode.viewfinder")
                    .padding(.horizontal, 10)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .disabled(identity == nil)
        }
    }

    private var deviceList: some View {
        List {
            Section {
                ForEach(peers) { peer in
                    if let identity {
                        NavigationLink {
                            DeviceSessionView(peer: peer, identity: identity)
                        } label: {
                            row(peer)
                        }
                    } else {
                        row(peer)
                    }
                }
                .onDelete { indexSet in
                    for index in indexSet {
                        PeerStore.remove(peers[index])
                    }
                    peers = PeerStore.load()
                }
            } header: {
                Text("Paired")
            }
        }
        .scrollContentBackground(.hidden)
    }

    private func row(_ peer: PeerRecord) -> some View {
        HStack(spacing: 12) {
            Image(systemName: DeviceGlyph.symbol(for: peer.name))
                .font(.system(size: 18, weight: .regular))
                .foregroundStyle(Color.meshAccent)
                .frame(width: 40, height: 40)
                .glassEffect(
                    .regular.tint(.white.opacity(0.05)),
                    in: RoundedRectangle(cornerRadius: 11, style: .continuous)
                )

            VStack(alignment: .leading, spacing: 3) {
                Text(peer.name)
                    .font(.headline)
                Text(peer.deviceID)
                    .font(.system(.footnote, design: .monospaced))
                    .foregroundStyle(.secondary)
                Text(peer.pairedAt, style: .date)
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
            }
        }
        .padding(.vertical, 5)
    }

    private func loadIdentity() {
        guard identity == nil else { return }
        do {
            identity = try IdentityStore.loadOrCreate()
        } catch {
            setupError = error.localizedDescription
        }
    }
}
