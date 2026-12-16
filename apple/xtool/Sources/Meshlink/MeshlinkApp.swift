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
                MeshStarfield()
                VStack(spacing: 0) {
                    topBar
                        .padding(.horizontal, 12)
                        .padding(.top, 6)
                    if peers.isEmpty {
                        Spacer()
                        emptyState
                            .padding(.horizontal, 20)
                        Spacer()
                    } else {
                        deviceList
                    }
                }
            }
            .toolbar(.hidden, for: .navigationBar)
            .sheet(isPresented: $pairing) {
                if let identity {
                    PairingView(identity: identity, initialLink: incomingLink) { _ in
                        peers = PeerStore.load()
                        pairing = false
                    }
                    .onDisappear { incomingLink = nil }
                    .presentationBackground(MeshTheme.ink)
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

    private var topBar: some View {
        HStack(spacing: 11) {
            Image(systemName: "point.3.connected.trianglepath.dotted")
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(MeshTheme.ion)
                .frame(width: 24, height: 24)
                .background(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(MeshTheme.panel)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                )
            Text("meshlink")
                .font(.meshDisplay(19))
                .tracking(-0.3)
                .foregroundStyle(MeshTheme.text)
            Spacer(minLength: 8)
            Button {
                pairing = true
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "plus")
                        .font(.system(size: 10, weight: .semibold))
                    Text("Pair")
                        .font(.system(size: 12, weight: .medium))
                }
                .foregroundStyle(MeshTheme.muted)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(Capsule().fill(MeshTheme.panel.opacity(0.72)))
                .overlay(Capsule().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
            .disabled(identity == nil)
        }
        .padding(.horizontal, 16)
        .frame(height: 52)
        .meshPanel(radius: 18)
    }

    private var emptyState: some View {
        VStack(spacing: 16) {
            Image(systemName: "point.3.connected.trianglepath.dotted")
                .font(.system(size: 46, weight: .light))
                .foregroundStyle(MeshTheme.ion)
            Text("No devices yet")
                .font(.meshDisplay(24))
                .foregroundStyle(MeshTheme.text)
            Text("Pair a Mac or PC to use this phone as a trackpad and keyboard.")
                .font(.system(size: 13))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 14)
            if let setupError {
                Text(setupError)
                    .font(.footnote)
                    .foregroundStyle(MeshTheme.coral)
            }
            Button {
                pairing = true
            } label: {
                Label("Pair a device", systemImage: "qrcode.viewfinder")
                    .font(.system(size: 14, weight: .semibold))
                    .padding(.horizontal, 10)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .disabled(identity == nil)
        }
        .padding(.vertical, 26)
        .padding(.horizontal, 18)
        .frame(maxWidth: .infinity)
        .meshPanel(radius: 24)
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
                                .padding(.horizontal, 14)
                                .padding(.vertical, 11)
                                .background(
                                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                                        .fill(MeshTheme.panel.opacity(0.82))
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                                        .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                                )
                                .shadow(color: .black.opacity(0.28), radius: 14, x: 0, y: 6)
                        }
                        .buttonStyle(.plain)
                        .listRowInsets(EdgeInsets(top: 5, leading: 16, bottom: 5, trailing: 16))
                        .listRowSeparator(.hidden)
                        .listRowBackground(Color.clear)
                    } else {
                        row(peer)
                            .listRowBackground(Color.clear)
                    }
                }
                .onDelete { indexSet in
                    for index in indexSet {
                        PeerStore.remove(peers[index])
                    }
                    peers = PeerStore.load()
                }
            } header: {
                MeshMicro("Paired")
                    .padding(.top, 16)
                    .padding(.bottom, 2)
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .padding(.top, 4)
    }

    private func row(_ peer: PeerRecord) -> some View {
        HStack(spacing: 12) {
            Image(systemName: DeviceGlyph.symbol(for: peer.name))
                .font(.system(size: 17, weight: .regular))
                .foregroundStyle(MeshTheme.ion)
                .frame(width: 40, height: 40)
                .background(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [MeshTheme.plateTop, MeshTheme.plateBottom],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                )

            VStack(alignment: .leading, spacing: 3) {
                Text(peer.name)
                    .font(.meshDisplay(17))
                    .foregroundStyle(MeshTheme.text)
                    .lineLimit(1)
                Text(peer.deviceID)
                    .font(.meshMono(10))
                    .foregroundStyle(MeshTheme.faint)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text(peer.pairedAt.formatted(date: .abbreviated, time: .omitted))
                    .font(.system(size: 10))
                    .foregroundStyle(MeshTheme.muted)
            }
            Spacer(minLength: 4)
            Image(systemName: "chevron.right")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(MeshTheme.faint)
        }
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
