import AppKit
import SwiftUI

struct PairComputerSheet: View {
    @ObservedObject var session: PairComputerSession
    var onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text("Pair with a computer")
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

            Text("Run the pairing command on the PC, then paste its link.")
                .font(.system(size: 11.5))
                .foregroundStyle(Theme.muted)
                .padding(.top, 7)

            content
                .padding(.top, 22)

            Spacer(minLength: 16)
        }
        .padding(26)
        .frame(width: 480, height: 560)
        .background(Theme.panel)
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
                Text("Select its screen on the canvas, then start edge control.")
                    .font(.system(size: 10.5))
                    .foregroundStyle(Theme.faint)
                    .multilineTextAlignment(.center)
                primaryButton("Done", action: onClose)
                    .frame(maxWidth: 200)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 24)

        case .confirming:
            VStack(spacing: 18) {
                Text(session.sasDisplay)
                    .font(.mono(30))
                    .tracking(4)
                    .foregroundStyle(Theme.text)
                Text("Compare this code with the PC terminal.")
                    .font(.system(size: 11))
                    .foregroundStyle(Theme.muted)
                primaryButton("Codes match") {
                    session.confirm()
                }
                .frame(maxWidth: 220)
                secondaryButton("Cancel") {
                    session.cancel()
                }
                .frame(maxWidth: 220)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 40)

        case .connecting:
            VStack(spacing: 14) {
                ProgressView()
                    .controlSize(.small)
                Text("Connecting to the PC…")
                    .font(.system(size: 11.5))
                    .foregroundStyle(Theme.muted)
                secondaryButton("Cancel") {
                    session.cancel()
                }
                .frame(maxWidth: 180)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 48)

        case .idle, .failed:
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("ON THE PC")
                        .font(.micro())
                        .tracking(1.4)
                        .foregroundStyle(Theme.faint)
                    Text(#"meshlinkd.exe pair --yes --name "PC" --port 47802 --target-port 47800 --host <PC-IP>"#)
                        .font(.mono(9.5))
                        .foregroundStyle(Theme.muted)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(Theme.ink)
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .strokeBorder(Theme.hairline, lineWidth: 1)
                        )
                )

                VStack(alignment: .leading, spacing: 6) {
                    Text("PAIRING LINK")
                        .font(.micro())
                        .tracking(1.4)
                        .foregroundStyle(Theme.faint)
                    TextField("meshlink://pair?v=1&h=…", text: $session.link, axis: .vertical)
                        .textFieldStyle(.plain)
                        .font(.mono(10))
                        .lineLimit(2 ... 4)
                        .padding(10)
                        .background(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .fill(Theme.ink)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                                        .strokeBorder(Theme.hairline, lineWidth: 1)
                                )
                        )
                }

                if case .failed(let message) = session.phase {
                    Text(message)
                        .font(.system(size: 10.5))
                        .foregroundStyle(Theme.coral)
                        .fixedSize(horizontal: false, vertical: true)
                }

                HStack(spacing: 10) {
                    secondaryButton("Paste") {
                        if let text = NSPasteboard.general.string(forType: .string) {
                            session.link = text
                        }
                    }
                    primaryButton("Pair") {
                        session.pair()
                    }
                    .disabled(session.link.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                .padding(.top, 2)

                Text("The PC must be reachable over LAN or Tailscale.")
                    .font(.system(size: 10))
                    .foregroundStyle(Theme.faint)
            }
        }
    }

    private func primaryButton(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.ink)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 9)
                .background(Capsule().fill(Theme.ion))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }

    private func secondaryButton(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Theme.muted)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 9)
                .background(
                    Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                )
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }
}
