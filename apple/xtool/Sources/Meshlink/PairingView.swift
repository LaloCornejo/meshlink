import SwiftUI
import UIKit
import MeshlinkKit

struct PairingView: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var controller: PairingController
    @State private var pasted = ""
    @State private var showPaste = false
    @State private var startedFromLink = false
    @State private var cameraUnavailable: String?

    private let initialLink: String?
    private let onPaired: (PeerRecord) -> Void

    init(
        identity: Identity,
        initialLink: String? = nil,
        onPaired: @escaping (PeerRecord) -> Void
    ) {
        _controller = StateObject(wrappedValue: PairingController(identity: identity))
        self.initialLink = initialLink
        self.onPaired = onPaired
    }

    private var isConnecting: Bool {
        if case .connecting = controller.phase { return true }
        return false
    }

    var body: some View {
        ZStack {
            MeshStarfield()
            switch controller.phase {
            case .scanning, .connecting:
                scanner
            case .confirming(let sas):
                scrollPanel { confirmation(sas) }
            case .paired(let peer):
                scrollPanel { success(peer) }
            case .failed(let message):
                scrollPanel { failure(message) }
            }
        }
        .preferredColorScheme(.dark)
        .interactiveDismissDisabled(isConnecting)
        .sheet(isPresented: $showPaste) {
            pasteSheet
                .presentationBackground(MeshTheme.ink)
        }
        .onAppear {
            guard !startedFromLink, let initialLink else { return }
            startedFromLink = true
            controller.begin(initialLink)
        }
        .onDisappear {
            if case .paired = controller.phase { return }
            controller.cancel()
        }
    }

    private func scrollPanel<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        let panel = content()
        return GeometryReader { proxy in
            ScrollView {
                panel
                    .frame(maxWidth: 420)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 24)
                    .frame(maxWidth: .infinity)
                    .frame(minHeight: proxy.size.height, alignment: .center)
            }
            .scrollIndicators(.hidden)
        }
    }

    private var scanner: some View {
        ZStack {
            ScannerView(
                onCode: { code in
                    controller.begin(code)
                },
                onUnavailable: { message in
                    cameraUnavailable = message
                }
            )
            .ignoresSafeArea()

            VStack(spacing: 0) {
                HStack {
                    Spacer()
                    Button {
                        controller.cancel()
                        dismiss()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 14, weight: .semibold))
                            .frame(width: 44, height: 44)
                    }
                    .buttonStyle(.glass)
                    .accessibilityLabel("Close")
                }

                if let cameraUnavailable {
                    Spacer()
                    cameraErrorPanel(cameraUnavailable)
                    Spacer()
                } else {
                    Spacer()

                    RoundedRectangle(cornerRadius: 28, style: .continuous)
                        .strokeBorder(MeshTheme.ion.opacity(0.85), lineWidth: 2)
                        .frame(width: 230, height: 230)
                        .shadow(color: MeshTheme.ion.opacity(0.25), radius: 18)

                    Spacer()

                    VStack(spacing: 7) {
                        Text(controller.phase == .connecting ? "Connecting…" : "Scan the code")
                            .font(.meshDisplay(21))
                            .foregroundStyle(MeshTheme.text)
                        Text("Open meshlink on your Mac or PC and point this camera at the QR code.")
                            .font(.system(size: 12.5))
                            .foregroundStyle(MeshTheme.muted)
                            .multilineTextAlignment(.center)
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 16)
                    .frame(maxWidth: .infinity)
                    .meshPanel(radius: 20)

                    Button {
                        showPaste = true
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "doc.on.clipboard")
                                .font(.system(size: 11, weight: .semibold))
                            Text("Paste a pairing link")
                                .font(.system(size: 12.5, weight: .medium))
                        }
                        .foregroundStyle(MeshTheme.ion)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                    }
                    .buttonStyle(.glass)
                    .padding(.top, 10)
                }
            }
            .padding(20)
        }
    }

    private func cameraErrorPanel(_ message: String) -> some View {
        VStack(spacing: 13) {
            Image(systemName: "camera.fill")
                .font(.system(size: 34, weight: .light))
                .foregroundStyle(MeshTheme.amber)
            Text("Camera unavailable")
                .font(.meshDisplay(22))
                .foregroundStyle(MeshTheme.text)
            Text(message)
                .font(.system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
            Button {
                if let url = URL(string: UIApplication.openSettingsURLString) {
                    UIApplication.shared.open(url)
                }
            } label: {
                Text("Open Settings")
                    .font(.system(size: 14, weight: .semibold))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .controlSize(.large)
            Button {
                showPaste = true
            } label: {
                Label("Paste a pairing link", systemImage: "doc.on.clipboard")
                    .font(.system(size: 14, weight: .semibold))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glass)
            .controlSize(.large)
        }
        .padding(22)
        .frame(maxWidth: 420)
        .meshPanel(radius: 24)
    }

    private func confirmation(_ sas: String) -> some View {
        VStack(spacing: 16) {
            Text("Compare the code")
                .font(.meshDisplay(24))
                .foregroundStyle(MeshTheme.text)
            HStack(spacing: 9) {
                ForEach(Array(sas.enumerated()), id: \.offset) { _, digit in
                    Text(String(digit))
                }
            }
            .font(.system(size: 52, weight: .semibold, design: .monospaced))
            .foregroundStyle(MeshTheme.ion)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .meshPlate(radius: 18)
            Text("The target shows the same six digits. Continue only if they match.")
                .font(.system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
            if !controller.targetName.isEmpty {
                Text(controller.targetName)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(MeshTheme.muted)
            }

            VStack(spacing: 10) {
                Button {
                    controller.confirm()
                } label: {
                    Text("Codes match")
                        .font(.system(size: 14, weight: .semibold))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)
                .controlSize(.large)

                Button {
                    controller.cancel()
                    dismiss()
                } label: {
                    Text("Cancel")
                        .font(.system(size: 14, weight: .medium))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glass)
                .controlSize(.large)
            }
            .padding(.top, 4)
        }
        .padding(22)
        .frame(maxWidth: .infinity)
        .meshPanel(radius: 24)
    }

    private func success(_ peer: PeerRecord) -> some View {
        VStack(spacing: 13) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 54))
                .foregroundStyle(MeshTheme.ion)
                .accessibilityHidden(true)
            Text("Paired")
                .font(.meshDisplay(25))
                .foregroundStyle(MeshTheme.text)
            Text(peer.name)
                .font(.meshDisplay(19))
                .foregroundStyle(MeshTheme.text)
            Text(peer.deviceID)
                .font(.meshMono(10.5))
                .foregroundStyle(MeshTheme.muted)
            Button {
                onPaired(peer)
                dismiss()
            } label: {
                Text("Done")
                    .font(.system(size: 14, weight: .semibold))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .controlSize(.large)
            .padding(.top, 6)
        }
        .padding(24)
        .frame(maxWidth: .infinity)
        .meshPanel(radius: 24)
    }

    private func failure(_ message: String) -> some View {
        VStack(spacing: 13) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 44))
                .foregroundStyle(MeshTheme.coral)
                .accessibilityHidden(true)
            Text("Pairing failed")
                .font(.meshDisplay(24))
                .foregroundStyle(MeshTheme.text)
            Text(message)
                .font(.system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
            VStack(spacing: 10) {
                Button {
                    controller.retry()
                } label: {
                    Text("Try again")
                        .font(.system(size: 14, weight: .semibold))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)
                .controlSize(.large)
                Button {
                    controller.cancel()
                    dismiss()
                } label: {
                    Text("Close")
                        .font(.system(size: 14, weight: .medium))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glass)
                .controlSize(.large)
            }
            .padding(.top, 4)
        }
        .padding(24)
        .frame(maxWidth: .infinity)
        .meshPanel(radius: 24)
    }

    private var pasteSheet: some View {
        NavigationStack {
            ZStack {
                MeshStarfield()
                VStack(alignment: .leading, spacing: 12) {
                    MeshMicro("Pairing link")
                    TextField("meshlink://pair?v=1&h=…", text: $pasted, axis: .vertical)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.meshMono(12))
                        .foregroundStyle(MeshTheme.text)
                        .meshField()
                    Text("Use this when the camera is unavailable, for example in the simulator.")
                        .font(.system(size: 12))
                        .foregroundStyle(MeshTheme.muted)
                    Spacer()
                }
                .padding(16)
            }
            .navigationTitle("Paste link")
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { showPaste = false }
                        .foregroundStyle(MeshTheme.muted)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Pair") {
                        showPaste = false
                        controller.begin(pasted.trimmingCharacters(in: .whitespacesAndNewlines))
                    }
                    .foregroundStyle(MeshTheme.ion)
                    .disabled(pasted.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
    }
}
