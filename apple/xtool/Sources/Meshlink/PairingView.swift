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
            Color.black.ignoresSafeArea()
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
                            .font(.headline)
                            .padding(10)
                            .background(.ultraThinMaterial, in: Circle())
                    }
                }

                Spacer()

                RoundedRectangle(cornerRadius: 30)
                    .strokeBorder(.white.opacity(0.55), lineWidth: 2)
                    .frame(width: 230, height: 230)

                Spacer()

                VStack(spacing: 8) {
                    Text(controller.phase == .connecting ? "Connecting…" : "Scan the pairing cloud on your Mac or PC")
                        .font(.headline)
                    Text("Point this camera at the pairing cloud. A QR code also works.")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }
                .padding(16)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 18))

                Button {
                    showPaste = true
                } label: {
                    Label("Paste a pairing link", systemImage: "doc.on.clipboard")
                        .font(.subheadline.weight(.medium))
                }
                .padding(.top, 14)
                .foregroundStyle(Color.meshAccent)
            }
            .padding(20)
        }
    }

    private func confirmation(_ sas: String) -> some View {
        VStack(spacing: 22) {
            Text("Compare the code")
                .font(.title2.weight(.semibold))
            Text(sas)
                .font(.system(size: 58, weight: .semibold, design: .monospaced))
                .tracking(10)
                .foregroundStyle(Color.meshAccent)
                .padding(.vertical, 6)
            Text("The target shows the same six digits. Continue only if they match.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 28)
            if !controller.targetName.isEmpty {
                Text(controller.targetName)
                    .font(.footnote)
                    .foregroundStyle(.tertiary)
            }

            VStack(spacing: 12) {
                Button {
                    controller.confirm()
                } label: {
                    Text("Codes match")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                .tint(Color.meshTint)

                Button(role: .cancel) {
                    controller.cancel()
                    dismiss()
                } label: {
                    Text("Cancel")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.glass)
            }
            .padding(.horizontal, 28)
            .padding(.top, 8)
        }
        .padding(24)
    }

    private func success(_ peer: PeerRecord) -> some View {
        VStack(spacing: 18) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 64))
                .foregroundStyle(.green)
            Text("Paired")
                .font(.title2.weight(.semibold))
            Text(peer.name)
                .font(.headline)
            Text(peer.deviceID)
                .font(.system(.footnote, design: .monospaced))
                .foregroundStyle(.secondary)
            Button {
                onPaired(peer)
                dismiss()
            } label: {
                Text("Done")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .padding(.horizontal, 40)
            .padding(.top, 12)
        }
    }

    private func failure(_ message: String) -> some View {
        VStack(spacing: 16) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 52))
                .foregroundStyle(.orange)
            Text("Pairing failed")
                .font(.title2.weight(.semibold))
            Text(message)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 28)
            Button {
                controller.retry()
            } label: {
                Text("Try again")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glassProminent)
            .tint(Color.meshTint)
            .padding(.horizontal, 40)
            Button("Close") {
                dismiss()
            }
            .foregroundStyle(.secondary)
        }
    }

    private var pasteSheet: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("meshlink://pair?v=1&h=…", text: $pasted, axis: .vertical)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.system(.footnote, design: .monospaced))
                } header: {
                    Text("Pairing link")
                } footer: {
                    Text("Use this when the camera is unavailable, for example in the simulator.")
                }
            }
            .navigationTitle("Paste link")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { showPaste = false }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Pair") {
                        showPaste = false
                        controller.begin(pasted.trimmingCharacters(in: .whitespacesAndNewlines))
                    }
                    .disabled(pasted.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
    }
}
