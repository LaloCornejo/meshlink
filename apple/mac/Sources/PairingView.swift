import SwiftUI

struct PairingView: View {
    @ObservedObject var session: PairingSession
    var onClose: () -> Void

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

            Text("Scan this QR code from the meshlink app on the iPhone or iPad.")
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
        .frame(width: 430, height: 560)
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
            VStack(spacing: 20) {
                qrTile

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

    @ViewBuilder
    private var qrTile: some View {
        if let matrix = session.qrMatrix {
            StyledQRCodeView(matrix: matrix)
                .frame(width: 236, height: 236)
        } else {
            ZStack {
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .fill(Theme.panel)
                ProgressView()
                    .controlSize(.small)
            }
            .frame(width: 236, height: 236)
        }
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


/// Gradient, rounded-module QR code with custom finder eyes and a center mark.
/// The light face and dark ink keep the code readable by the camera scanner.
private struct StyledQRCodeView: View {
    let matrix: [[Bool]]

    private static let faceStart = Color(red: 0.965, green: 0.992, blue: 0.986)
    private static let faceEnd = Color(red: 0.925, green: 0.950, blue: 1.0)
    private static let inkTeal = Color(red: 0.020, green: 0.200, blue: 0.200)
    private static let inkNavy = Color(red: 0.040, green: 0.130, blue: 0.260)
    private static let inkViolet = Color(red: 0.150, green: 0.070, blue: 0.340)
    private static let ion = Color(red: 0.373, green: 0.890, blue: 0.808)
    private static let violet = Color(red: 0.706, green: 0.608, blue: 1.0)

    private var badgeDiameter: CGFloat {
        let count = matrix.count
        guard count > 0 else { return 0 }
        let cell = 236.0 / (CGFloat(count) + 8.0)
        return cell * 4.6 * 2.0 * 0.94
    }

    var body: some View {
        let side = 236.0
        Canvas { context, size in
            let sideLength = min(size.width, size.height)
            let faceRect = CGRect(origin: .zero, size: CGSize(width: sideLength, height: sideLength))
            let faceShading = GraphicsContext.Shading.linearGradient(
                Gradient(colors: [Self.faceStart, Self.faceEnd]),
                startPoint: .zero,
                endPoint: CGPoint(x: sideLength, y: sideLength)
            )
            let inkShading = GraphicsContext.Shading.linearGradient(
                Gradient(colors: [Self.inkTeal, Self.inkNavy, Self.inkViolet]),
                startPoint: .zero,
                endPoint: CGPoint(x: sideLength, y: sideLength)
            )
            let facePath = Path(roundedRect: faceRect, cornerRadius: 24, style: .continuous)
            context.fill(facePath, with: faceShading)

            let count = matrix.count
            guard count > 0 else { return }
            let quiet = 4.0
            let cell = sideLength / (CGFloat(count) + quiet * 2)
            let origin = quiet * cell

            func isFinder(_ row: Int, _ column: Int) -> Bool {
                (row < 7 && column < 7)
                    || (row < 7 && column >= count - 7)
                    || (row >= count - 7 && column < 7)
            }

            let moduleInset = cell * 0.04
            let moduleSize = cell - moduleInset * 2
            let moduleRadius = moduleSize * 0.28
            for row in 0 ..< count {
                for column in 0 ..< count where matrix[row][column] && !isFinder(row, column) {
                    let rect = CGRect(
                        x: origin + CGFloat(column) * cell + moduleInset,
                        y: origin + CGFloat(row) * cell + moduleInset,
                        width: moduleSize,
                        height: moduleSize
                    )
                    context.fill(Path(roundedRect: rect, cornerRadius: moduleRadius), with: inkShading)
                }
            }

            let finders = [(0, 0), (0, count - 7), (count - 7, 0)]
            for (row, column) in finders {
                let x = origin + CGFloat(column) * cell
                let y = origin + CGFloat(row) * cell
                context.fill(
                    Path(roundedRect: CGRect(x: x, y: y, width: 7 * cell, height: 7 * cell), cornerRadius: 1.75 * cell),
                    with: inkShading
                )
                context.fill(
                    Path(
                        roundedRect: CGRect(x: x + cell, y: y + cell, width: 5 * cell, height: 5 * cell),
                        cornerRadius: 1.15 * cell
                    ),
                    with: faceShading
                )
                context.fill(
                    Path(
                        roundedRect: CGRect(x: x + 2 * cell, y: y + 2 * cell, width: 3 * cell, height: 3 * cell),
                        cornerRadius: 0.85 * cell
                    ),
                    with: inkShading
                )
            }

            let center = origin + CGFloat(count) * cell * 0.5
            let badgeRadius = cell * 4.6
            let badgeRect = CGRect(
                x: center - badgeRadius,
                y: center - badgeRadius,
                width: badgeRadius * 2,
                height: badgeRadius * 2
            )
            context.fill(Path(ellipseIn: badgeRect), with: inkShading)
            let ringRect = badgeRect.insetBy(dx: 1.5, dy: 1.5)
            context.stroke(
                Path(ellipseIn: ringRect),
                with: .linearGradient(
                    Gradient(colors: [Self.ion, Self.violet]),
                    startPoint: CGPoint(x: ringRect.minX, y: ringRect.minY),
                    endPoint: CGPoint(x: ringRect.maxX, y: ringRect.maxY)
                ),
                lineWidth: 1.5
            )
        }
        .frame(width: side, height: side)
        .overlay(
            Image("Brand")
                .resizable()
                .interpolation(.high)
                .scaledToFit()
                .frame(width: badgeDiameter, height: badgeDiameter)
                .clipShape(Circle())
        )
        .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 24, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            Self.ion.opacity(0.75),
                            Self.violet.opacity(0.55),
                            Self.ion.opacity(0.25),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    ),
                    lineWidth: 1.1
                )
        )
        .shadow(color: Self.ion.opacity(0.16), radius: 24)
        .shadow(color: .black.opacity(0.45), radius: 18, y: 10)
    }
}
