import SwiftUI

struct CanvasPane: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var appeared = false
    @State private var dragStart: [String: CGPoint] = [:]
    @State private var pan: CGSize = .zero
    @State private var panStart: CGSize?
    @State private var zoom: CGFloat = 1
    @State private var zoomStart: CGFloat?

    var body: some View {
        GeometryReader { proxy in
            let metrics = layoutMetrics(in: proxy.size)

            ZStack {
                Starfield()

                Color.clear
                    .contentShape(Rectangle())
                    .gesture(panGesture)
                    .simultaneousGesture(zoomGesture)

                ZStack {
                    ForEach(Array(model.plates.enumerated()), id: \.element.id) { index, plate in
                        PlateView(
                            plate: plate,
                            selected: model.selectedID == plate.id,
                            dragging: model.draggedID == plate.id
                        )
                        .frame(width: plate.canvasSize.width, height: plate.canvasSize.height)
                        .scaleEffect(metrics.scale, anchor: .topLeading)
                        .frame(
                            width: plate.canvasSize.width * metrics.scale,
                            height: plate.canvasSize.height * metrics.scale,
                            alignment: .topLeading
                        )
                        .position(
                            x: metrics.origin.x + (CGFloat(plate.x) + plate.canvasSize.width / 2) * metrics.scale,
                            y: metrics.origin.y + (CGFloat(plate.y) + plate.canvasSize.height / 2) * metrics.scale
                        )
                        .opacity(appeared ? 1 : 0)
                        .offset(y: appeared ? 0 : 8)
                        .animation(
                            reduceMotion
                                ? nil
                                : .spring(response: 0.5, dampingFraction: 0.88)
                                    .delay(Double(index) * 0.04),
                            value: appeared
                        )
                        .gesture(dragGesture(for: plate, scale: metrics.scale * zoom))
                        .onTapGesture {
                            model.selectedID = plate.id
                        }
                        .zIndex(model.draggedID == plate.id ? 10 : (model.selectedID == plate.id ? 5 : 1))
                    }

                    bridges(origin: metrics.origin, scale: metrics.scale)

                    if let guide = model.dockGuide {
                        dockGuide(guide, origin: metrics.origin, scale: metrics.scale)
                    }

                    if model.plates.count < 2 {
                        Text("Pair another device to bridge its edge.")
                            .font(.system(size: 11))
                            .foregroundStyle(Theme.faint)
                            .position(x: metrics.safe.midX, y: proxy.size.height - 72)
                    }
                }
                .frame(width: proxy.size.width, height: proxy.size.height, alignment: .topLeading)
                .scaleEffect(zoom, anchor: .topLeading)
                .offset(x: pan.width, y: pan.height)
            }
            .clipped()
            .overlay(alignment: .topLeading) {
                header
            }
        }
        .background(Theme.ink)
        .onAppear { appeared = true }
    }

    private struct CanvasMetrics {
        let origin: CGPoint
        let scale: CGFloat
        let safe: CGRect
    }

    private func layoutMetrics(in size: CGSize) -> CanvasMetrics {
        let margin: CGFloat = 12
        let gap: CGFloat = 10
        let titleHeight: CGFloat = 52
        let statusHeight: CGFloat = 30
        let headerHeight: CGFloat = 86

        let left = margin + (model.leftSidebarCollapsed ? 0 : 238 + gap)
        let right = margin + (model.rightSidebarCollapsed ? 0 : 264 + gap)
        let top = margin + titleHeight + gap + headerHeight + 10
        let bottom = margin + statusHeight + gap
        let safe = CGRect(
            x: left,
            y: top,
            width: max(size.width - left - right, 160),
            height: max(size.height - top - bottom, 140)
        )

        let plates = model.plates
        guard !plates.isEmpty else {
            return CanvasMetrics(
                origin: CGPoint(x: safe.midX, y: safe.midY),
                scale: 1,
                safe: safe
            )
        }

        let minX = plates.map { CGFloat($0.x) }.min() ?? 0
        let minY = plates.map { CGFloat($0.y) }.min() ?? 0
        let maxX = plates.map { CGFloat($0.x) + $0.canvasSize.width }.max() ?? 1
        let maxY = plates.map { CGFloat($0.y) + $0.canvasSize.height }.max() ?? 1
        let boxW = max(maxX - minX, 1)
        let boxH = max(maxY - minY, 1)
        let pad: CGFloat = 24
        let fit = min((safe.width - pad * 2) / boxW, (safe.height - pad * 2) / boxH, 1)
        let scale = max(fit, 0.05)
        let origin = CGPoint(
            x: safe.minX + (safe.width - boxW * scale) / 2 - minX * scale,
            y: safe.minY + (safe.height - boxH * scale) / 2 - minY * scale
        )
        return CanvasMetrics(origin: origin, scale: scale, safe: safe)
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 16) {
            VStack(alignment: .leading, spacing: 3) {
                Text("Arrangement")
                    .font(.display(25))
                    .tracking(-0.4)
                    .foregroundStyle(Theme.text)
                Text("Drag a screen against another to bridge edges.")
                    .font(.system(size: 11))
                    .foregroundStyle(Theme.muted)
            }

            Spacer(minLength: 12)

            Button {
                model.autoArrange()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "arrow.left.and.right")
                        .font(.system(size: 10, weight: .medium))
                    Text("Auto-arrange")
                        .font(.system(size: 10.5, weight: .medium))
                }
                .foregroundStyle(Theme.muted)
                .padding(.horizontal, 11)
                .padding(.vertical, 6)
                .background(
                    Capsule().strokeBorder(Theme.hairline, lineWidth: 1)
                )
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
        }
        .frame(height: 86)
        .padding(.leading, 16 + (model.leftSidebarCollapsed ? 0 : 248))
        .padding(.trailing, 16 + (model.rightSidebarCollapsed ? 0 : 274))
        .padding(.top, 74)
    }

    private var panGesture: some Gesture {
        DragGesture(minimumDistance: 1)
            .onChanged { value in
                if panStart == nil {
                    panStart = pan
                }
                guard let start = panStart else { return }
                pan = CGSize(
                    width: start.width + value.translation.width,
                    height: start.height + value.translation.height
                )
            }
            .onEnded { _ in
                panStart = nil
            }
    }

    private var zoomGesture: some Gesture {
        MagnificationGesture()
            .onChanged { value in
                if zoomStart == nil {
                    zoomStart = zoom
                }
                guard let start = zoomStart else { return }
                zoom = min(max(start * value, 0.45), 2.4)
            }
            .onEnded { _ in
                zoomStart = nil
            }
    }

    private func bridges(origin: CGPoint, scale: CGFloat) -> some View {
        Canvas { context, _ in
            for bridge in model.bridges {
                let a = CGPoint(
                    x: origin.x + bridge.start.x * scale,
                    y: origin.y + bridge.start.y * scale
                )
                let b = CGPoint(
                    x: origin.x + bridge.end.x * scale,
                    y: origin.y + bridge.end.y * scale
                )
                var path = Path()
                path.move(to: a)
                path.addLine(to: b)

                context.stroke(path, with: .color(Theme.ion.opacity(0.16)), lineWidth: 9)
                context.stroke(path, with: .color(Theme.ion.opacity(0.9)), lineWidth: 1.5)

                let midX = bridge.mid.x * scale + origin.x
                let midY = bridge.mid.y * scale + origin.y
                let glow = CGRect(x: midX - 7, y: midY - 7, width: 14, height: 14)
                context.fill(Path(ellipseIn: glow), with: .color(Theme.ion.opacity(0.12)))
                let node = CGRect(x: midX - 2.5, y: midY - 2.5, width: 5, height: 5)
                context.fill(Path(ellipseIn: node), with: .color(Theme.ion))

                let capsuleWidth: CGFloat = 48
                let capsuleHeight: CGFloat = 17
                let center: CGPoint
                if bridge.isVertical {
                    let direction: CGFloat = bridge.aEdge == .right ? -1 : 1
                    center = CGPoint(x: midX + direction * 34, y: midY)
                } else {
                    let direction: CGFloat = bridge.aEdge == .bottom ? -1 : 1
                    center = CGPoint(x: midX, y: midY + direction * 22)
                }
                let capsule = CGRect(
                    x: center.x - capsuleWidth / 2,
                    y: center.y - capsuleHeight / 2,
                    width: capsuleWidth,
                    height: capsuleHeight
                )
                let capsulePath = Path(roundedRect: capsule, cornerRadius: 8.5)
                context.fill(capsulePath, with: .color(Theme.ink.opacity(0.92)))
                context.stroke(capsulePath, with: .color(Theme.ion.opacity(0.45)), lineWidth: 0.8)
                context.draw(
                    Text("LINK")
                        .font(.system(size: 7, weight: .semibold))
                        .foregroundColor(Theme.ion.opacity(0.9)),
                    at: center
                )
            }
        }
        .allowsHitTesting(false)
    }

    private func dockGuide(_ rect: CGRect, origin: CGPoint, scale: CGFloat) -> some View {
        Canvas { context, _ in
            let moved = CGRect(
                x: origin.x + rect.minX * scale,
                y: origin.y + rect.minY * scale,
                width: rect.width * scale,
                height: rect.height * scale
            )
            context.stroke(
                Path(roundedRect: moved, cornerRadius: 1),
                with: .color(Theme.ion.opacity(0.75)),
                style: StrokeStyle(lineWidth: 1, dash: [4, 4])
            )
        }
        .allowsHitTesting(false)
    }

    private func dragGesture(for plate: Plate, scale: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 1)
            .onChanged { value in
                if dragStart[plate.id] == nil {
                    dragStart[plate.id] = CGPoint(x: plate.x, y: plate.y)
                    model.beginDrag(plate.id)
                }
                guard let start = dragStart[plate.id] else { return }
                let factor = max(scale, 0.05)
                model.drag(
                    plate.id,
                    to: CGPoint(
                        x: start.x + value.translation.width / factor,
                        y: start.y + value.translation.height / factor
                    )
                )
            }
            .onEnded { _ in
                dragStart[plate.id] = nil
                model.endDrag(plate.id)
            }
    }
}

struct PlateView: View {
    let plate: Plate
    let selected: Bool
    let dragging: Bool
    @State private var hover = false

    var body: some View {
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [Theme.plateTop, Theme.plateBottom],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )

            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(
                    RadialGradient(
                        colors: [Color.white.opacity(0.045), .clear],
                        center: .topLeading,
                        startRadius: 0,
                        endRadius: 280
                    )
                )

            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [Color.white.opacity(0.018), .clear],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .strokeBorder(
                    selected ? Theme.ion.opacity(0.85) : (hover ? Theme.hairlineStrong : Theme.hairline),
                    lineWidth: selected ? 1.2 : 1
                )

            VStack(spacing: 0) {
                Rectangle()
                    .fill(
                        LinearGradient(
                            colors: [Color.white.opacity(0.16), .clear],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                    )
                    .frame(height: 1)
                    .padding(.horizontal, 14)
                    .padding(.top, 1)
                Spacer()
            }

            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 7) {
                    Text(plate.name)
                        .font(.display(15))
                        .foregroundStyle(Theme.text)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Circle()
                        .fill(plate.online ? Theme.ion : Theme.faint)
                        .frame(width: 4.5, height: 4.5)
                }

                Spacer(minLength: 0)

                HStack(spacing: 8) {
                    Text(plate.platform.label.uppercased())
                        .font(.micro())
                        .tracking(1.1)
                        .foregroundStyle(Theme.faint)
                    Rectangle()
                        .fill(Theme.hairline)
                        .frame(width: 12, height: 1)
                    Text("\(plate.screenWidth) × \(plate.screenHeight)")
                        .font(.mono(9))
                        .foregroundStyle(Theme.muted)
                }
            }
            .padding(14)
        }
        .opacity(plate.online ? 1 : 0.55)
        .shadow(
            color: .black.opacity(dragging ? 0.6 : 0.32),
            radius: dragging ? 26 : 15,
            x: 0,
            y: dragging ? 18 : 9
        )
        .shadow(
            color: selected ? Theme.ion.opacity(0.12) : .clear,
            radius: 22
        )
        .scaleEffect(dragging ? 1.015 : 1)
        .animation(.spring(response: 0.28, dampingFraction: 0.9), value: dragging)
        .contentShape(RoundedRectangle(cornerRadius: 11, style: .continuous))
        .onHover { hover = $0 }
    }
}
