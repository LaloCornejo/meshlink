import SwiftUI
import MeshlinkKit

struct PairingView: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var controller: PairingController
    @State private var pasted = ""
    @State private var showPaste = false
    @State private var startedFromLink = false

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

    var body: some View {
        ZStack {
            MeshStarfield()
            switch controller.phase {
            case .scanning, .connecting:
                scanner
            case .confirming(let sas):
                confirmation(sas)
            case .paired(let peer):
                success(peer)
            case .failed(let message):
                failure(message)
            }
        }
        .preferredColorScheme(.dark)
        .sheet(isPresented: $showPaste) {
            pasteSheet
                .presentationBackground(MeshTheme.ink)
        }
        .onAppear {
            guard !startedFromLink, let initialLink else { return }
            startedFromLink = true
            controller.begin(initialLink)
        }
    }

    private var scanner: some View {
        ZStack {
            ScannerView { code in
                controller.begin(code)
            }
            .ignoresSafeArea()

            VStack(spacing: 0) {
                HStack {
                    Spacer()
                    Button {
                        controller.cancel()
                        dismiss()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(MeshTheme.text)
                            .frame(width: 38, height: 38)
                            .meshCapsule()
                    }
                    .buttonStyle(.plain)
                }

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
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)
                    .meshCapsule()
                }
                .buttonStyle(.plain)
                .padding(.top, 12)
            }
            .padding(20)
        }
    }

    private func confirmation(_ sas: String) -> some View {
        VStack(spacing: 18) {
            MeshMicro("Pairing code")
            Text("Compare the code")
                .font(.meshDisplay(24))
                .foregroundStyle(MeshTheme.text)
            Text(sas)
                .font(.system(size: 54, weight: .semibold, design: .monospaced))
                .tracking(9)
                .foregroundStyle(MeshTheme.ion)
                .padding(.vertical, 8)
                .padding(.horizontal, 14)
                .frame(maxWidth: .infinity)
                .background(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .fill(MeshTheme.ink.opacity(0.72))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                )
            Text("The target shows the same six digits. Continue only if they match.")
                .font(.system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
            if !controller.targetName.isEmpty {
                Text(controller.targetName)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(MeshTheme.faint)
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
            .padding(.top, 6)
        }
        .padding(22)
        .meshPanel(radius: 24)
        .padding(.horizontal, 18)
    }

    private func success(_ peer: PeerRecord) -> some View {
        VStack(spacing: 14) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 54))
                .foregroundStyle(MeshTheme.ion)
            Text("Paired")
                .font(.meshDisplay(25))
                .foregroundStyle(MeshTheme.text)
            MeshMicro("Device")
            Text(peer.name)
                .font(.meshDisplay(19))
                .foregroundStyle(MeshTheme.text)
            Text(peer.deviceID)
                .font(.meshMono(10))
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
            .padding(.top, 8)
        }
        .padding(24)
        .meshPanel(radius: 24)
        .padding(.horizontal, 20)
    }

    private func failure(_ message: String) -> some View {
        VStack(spacing: 14) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 44))
                .foregroundStyle(MeshTheme.coral)
            Text("Pairing failed")
                .font(.meshDisplay(24))
                .foregroundStyle(MeshTheme.text)
            Text(message)
                .font(.system(size: 12.5))
                .foregroundStyle(MeshTheme.muted)
                .multilineTextAlignment(.center)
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
            .padding(.top, 4)
            Button {
                dismiss()
            } label: {
                Text("Close")
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(MeshTheme.muted)
            }
            .buttonStyle(.plain)
        }
        .padding(24)
        .meshPanel(radius: 24)
        .padding(.horizontal, 20)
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
                        .padding(14)
                        .background(
                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                .fill(MeshTheme.panel.opacity(0.85))
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                        )
                    Text("Use this when the camera is unavailable, for example in the simulator.")
                        .font(.system(size: 12))
                        .foregroundStyle(MeshTheme.faint)
                    Spacer()
                }
                .padding(18)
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
