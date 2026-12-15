import MeshlinkKit
import SwiftUI

struct PairingView: View {
    @ObservedObject var session: PairingSession
    var onClose: () -> Void
    @State private var showQR = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text("Pair a device")
                    .font(.display(23))
                    .tracking(-0.3)
                    .foregroundStyle(Theme.text)
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Theme.muted)
                        .padding(6)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }

            Text("Scan the pairing cloud from the meshlink app on the iPhone or iPad.")
                .font(.system(size: 11.5))
                .foregroundStyle(Theme.muted)
                .padding(.top, 7)

            content
                .frame(maxWidth: .infinity)
                .padding(.top, 26)

            Spacer(minLength: 18)

            status
        }
        .padding(26)
        .frame(width: 470, height: 680)
        .background(Theme.panel)
        .preferredColorScheme(.dark)
    }

    @ViewBuilder
    private var content: some View {
        switch session.phase {
        case .paired(let name):
            VStack(spacing: 16) {
                Image(systemName: "checkmark")
                    .font(.system(size: 26, weight: .light))
                    .foregroundStyle(Theme.ion)
                    .frame(width: 64, height: 64)
                    .background(Circle().strokeBorder(Theme.ion.opacity(0.5), lineWidth: 1))
                Text("\(name) is paired.")
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Theme.text)
                if let sas = session.sas {
                    Text(formatted(sas))
                        .font(.mono(18))
                        .tracking(2)
                        .foregroundStyle(Theme.muted)
                }
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 30)

        case .failed(let message):
            VStack(alignment: .leading, spacing: 10) {
                Text("Pairing did not start.")
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Theme.text)
                Text(message)
                    .font(.system(size: 11))
                    .foregroundStyle(Theme.coral)
                    .fixedSize(horizontal: false, vertical: true)
                Text("Port 47802 must be free. Stop the Rust daemon if it is running.")
                    .font(.system(size: 10.5))
                    .foregroundStyle(Theme.faint)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 30)

        case .waiting, .confirming:
            VStack(spacing: 14) {
                codeCarrier

                HStack(spacing: 18) {
                    if cloudAvailable {
                        Button(showQR ? "Use cloud" : "Use QR") {
                            showQR.toggle()
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundStyle(Theme.ion)
                    }
                    Button("Copy link") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(session.link, forType: .string)
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 10.5, weight: .medium))
                    .foregroundStyle(Theme.muted)
                }

                if let selected = session.selected {
                    Menu {
                        ForEach(session.addresses) { address in
                            Button("\(address.label) · \(address.host)") {
                                session.select(address)
                            }
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Text("Via \(selected.label)")
                                .font(.system(size: 10.5, weight: .medium))
                                .foregroundStyle(Theme.muted)
                            Text(selected.host)
                                .font(.mono(9))
                                .foregroundStyle(Theme.faint)
                            Image(systemName: "chevron.down")
                                .font(.system(size: 7, weight: .semibold))
                                .foregroundStyle(Theme.faint)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(Capsule().strokeBorder(Theme.hairline, lineWidth: 1))
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()
                    .disabled(session.phase != .waiting)
                } else {
                    Text("No LAN or Tailscale address found.")
                        .font(.system(size: 10.5))
                        .foregroundStyle(Theme.coral)
                }

                if let sas = session.sas {
                    VStack(spacing: 5) {
                        Text(formatted(sas))
                            .font(.mono(24))
                            .tracking(3)
                            .foregroundStyle(Theme.text)
                        Text("Compare this code on both screens.")
                            .font(.system(size: 10))
                            .foregroundStyle(Theme.faint)
                    }
                } else {
                    Text("The six-digit code appears after the scan.")
                        .font(.system(size: 10))
                        .foregroundStyle(Theme.faint)
                }
            }
        }
    }

    private var cloudAvailable: Bool {
        VisualCode.frames(for: session.link) != nil
    }

    private var cloudMode: PairingCloudView.Mode {
        if case .confirming = session.phase { return .confirming }
        return .waiting
    }

    @ViewBuilder
    private var codeCarrier: some View {
        if cloudAvailable, !showQR {
            PairingCloudView(link: session.link, mode: cloudMode)
        } else {
            qrTile
        }
    }

    private var qrTile: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(Color.white)
            if let image = session.qrImage {
                Image(nsImage: image)
                    .interpolation(.none)
                    .resizable()
                    .scaledToFit()
                    .padding(14)
            } else {
                ProgressView()
                    .controlSize(.small)
            }
        }
        .frame(width: 208, height: 208)
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(Theme.ion.opacity(isConfirming ? 0.45 : 0.18), lineWidth: 1)
        )
        .shadow(color: .black.opacity(0.4), radius: 18, y: 10)
    }

    private var status: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(statusColor)
                .frame(width: 5, height: 5)
            Text(statusText)
                .font(.system(size: 10.5))
                .foregroundStyle(Theme.muted)
            Spacer()
            if case .paired = session.phase {
                Button("Done", action: onClose)
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(Theme.ion)
            }
        }
        .padding(.top, 12)
    }

    private var isConfirming: Bool {
        if case .confirming = session.phase { return true }
        return false
    }

    private var statusColor: Color {
        switch session.phase {
        case .waiting: Theme.ion
        case .confirming: Theme.amber
        case .paired: Theme.ion
        case .failed: Theme.coral
        }
    }

    private var statusText: String {
        switch session.phase {
        case .waiting: "Waiting for a device"
        case .confirming: "Confirm the code on your phone"
        case .paired: "Pairing complete"
        case .failed: "Pairing stopped"
        }
    }

    private func formatted(_ sas: String) -> String {
        guard sas.count == 6 else { return sas }
        let middle = sas.index(sas.startIndex, offsetBy: 3)
        return "\(sas[..<middle]) \(sas[middle...])"
    }
}
