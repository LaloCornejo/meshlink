import SwiftUI
import UIKit
import UniformTypeIdentifiers

struct RemoteView: View {
    @StateObject private var model: RemoteInputModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.verticalSizeClass) private var verticalSizeClass
    @State private var keyboardVisible = true
    @State private var showText = false
    @State private var text = ""
    @State private var showFileImporter = false
    @State private var headerExpanded = false
    @State private var lastToggle = Date.distantPast
    @State private var headerContentVisible = false
    @State private var videoZoom: CGFloat = 1
    @State private var videoOffset: CGSize = .zero
    @State private var pinchLastCenter: CGPoint = .zero
    @Namespace private var headerNamespace

    private let onReconnect: () -> Void

    init(remote: RemoteSession, onReconnect: @escaping () -> Void) {
        _model = StateObject(wrappedValue: RemoteInputModel(remote: remote))
        self.onReconnect = onReconnect
    }

    var body: some View {
        VStack(spacing: 0) {
            GeometryReader { proxy in
                ZStack(alignment: .bottom) {
                    if let frame = model.frame {
                        ZStack {
                            Color.black
                            Image(uiImage: frame)
                                .resizable()
                                .scaledToFit()
                                .scaleEffect(videoZoom)
                                .offset(videoOffset)
                        }
                        .frame(
                            width: max(proxy.size.width - 16, 1),
                            height: max(proxy.size.height - 16, 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 20, style: .continuous)
                                .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                        )
                        .padding(.top, 8)
                        .allowsHitTesting(false)
                    }

                    TrackpadSurface(
                        onMove: { delta, size in
                            model.move(by: delta, in: size)
                        },
                        onScroll: { delta in
                            model.scroll(by: delta)
                        },
                        onClick: { button in
                            model.click(button: button)
                        },
                        onDragStart: {
                            model.dragDown()
                        },
                        onDragEnd: {
                            model.dragUp()
                        },
                        onPinch: handlePinch
                    )
                    .background(
                        RoundedRectangle(cornerRadius: 20, style: .continuous)
                            .fill(MeshTheme.panel.opacity(model.frame == nil ? 0.55 : 0.18))
                            .overlay(
                                RoundedRectangle(cornerRadius: 20, style: .continuous)
                                    .strokeBorder(MeshTheme.hairline, lineWidth: 0.8)
                            )
                    )
                    .padding(.horizontal, 8)
                    .padding(.top, 8)

                    if model.frame == nil {
                        VStack(spacing: 8) {
                            ProgressView()
                            Text("Waiting for screen…")
                                .font(.system(size: 12))
                                .foregroundStyle(MeshTheme.muted)
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .allowsHitTesting(false)
                    } else {
                        Text("tap to click · two fingers to scroll · pinch to zoom")
                            .font(.system(size: 10.5))
                            .foregroundStyle(MeshTheme.muted)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 5)
                            .background(Capsule().fill(MeshTheme.ink.opacity(0.72)))
                            .overlay(Capsule().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
                            .padding(.bottom, 10)
                            .allowsHitTesting(false)
                    }
                }
                .frame(width: proxy.size.width, height: proxy.size.height, alignment: .bottom)
                .overlay(alignment: .bottomTrailing) {
                    if videoZoom > 1.05 {
                        Button {
                            withAnimation(.spring(response: 0.28, dampingFraction: 0.85)) {
                                videoZoom = 1
                                videoOffset = .zero
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "arrow.down.right.and.arrow.up.left")
                                    .font(.system(size: 9, weight: .semibold))
                                Text(String(format: "%.1f×", videoZoom))
                                    .font(.system(size: 10.5, weight: .semibold))
                            }
                            .foregroundStyle(MeshTheme.text)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 6)
                            .background(Capsule().fill(MeshTheme.ink.opacity(0.78)))
                            .overlay(Capsule().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
                        }
                        .buttonStyle(.plain)
                        .padding(.trailing, 16)
                        .padding(.bottom, 12)
                        .accessibilityLabel("Reset video zoom")
                    }
                }
            }

            if keyboardVisible {
                KeyboardView(model: model, compact: verticalSizeClass == .compact)
                    .frame(height: verticalSizeClass == .compact ? 216 : 268)
            }
        }
        .background(MeshTheme.ink.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .overlay(alignment: .top) {
            chrome
        }
        .onKeyPress(phases: [.down, .up]) { press in
            model.hardwareKey(press) ? .handled : .ignored
        }
        .sheet(isPresented: $showText) {
            textSheet
        }
        .fileImporter(
            isPresented: $showFileImporter,
            allowedContentTypes: [.data],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                model.sendFile(url)
            }
        }
        .onChange(of: model.connected) { _, connected in
            if !connected {
                withAnimation(.spring(response: 0.5, dampingFraction: 0.8)) {
                    headerExpanded = true
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.10) {
                    withAnimation(.easeOut(duration: 0.22)) {
                        headerContentVisible = true
                    }
                }
            }
        }
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            model.stop()
        }
    }

    private var chrome: some View {
        VStack(alignment: .leading, spacing: 8) {
            GlassEffectContainer(spacing: 12) {
                if headerExpanded {
                    headerBar
                        .glassEffectID("remoteHeader", in: headerNamespace)
                } else {
                    HStack(spacing: 10) {
                        backButton
                        menuCircle
                    }
                    .glassEffectID("remoteHeader", in: headerNamespace)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            if !model.connected {
                Button {
                    onReconnect()
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "wifi.exclamationmark")
                        Text("Connection lost")
                        Text("Reconnect")
                            .fontWeight(.semibold)
                    }
                    .font(.system(size: 12.5, weight: .medium))
                    .foregroundStyle(MeshTheme.text)
                    .frame(minHeight: 44)
                }
                .buttonStyle(.glass)
                .tint(MeshTheme.coral)
            } else if let notice = model.notice {
                Text(notice)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(MeshTheme.muted)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .meshCapsule()
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 8)
    }

    private var backButton: some View {
        Button {
            dismiss()
        } label: {
            Image(systemName: "chevron.left")
                .font(.system(size: 15, weight: .semibold))
                .frame(width: 44, height: 44)
                .contentShape(Circle())
        }
        .buttonStyle(HeaderIconStyle())
        .glassEffect(.regular.tint(MeshTheme.panel.opacity(0.86)), in: Circle())
        .overlay(Circle().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
        .shadow(color: .black.opacity(0.35), radius: 10, y: 5)
        .accessibilityLabel("Back")
    }

    /// Collapsed state. The glass morphs into the header bar; the icon never
    /// moves or scales.
    private var menuCircle: some View {
        Button {
            toggleHeader()
        } label: {
            ZStack(alignment: .topTrailing) {
                menuGlyph(size: 56)

                Circle()
                    .fill(model.connected ? MeshTheme.ion : MeshTheme.coral)
                    .frame(width: 6, height: 6)
                    .overlay(
                        Circle().strokeBorder(Color.black.opacity(0.35), lineWidth: 1)
                    )
                    .shadow(
                        color: (model.connected ? MeshTheme.ion : MeshTheme.coral).opacity(0.6),
                        radius: 3
                    )
                    .offset(x: -13, y: 13)
            }
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.tint(MeshTheme.panel.opacity(0.86)), in: Circle())
        .overlay(Circle().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
        .shadow(color: .black.opacity(0.35), radius: 10, y: 5)
        .accessibilityLabel("Show remote controls")
    }

    private var headerBar: some View {
        HStack(spacing: 0) {
            Button {
                toggleHeader()
            } label: {
                menuGlyph(size: 56)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Collapse controls")

            Rectangle()
                .fill(MeshTheme.hairline)
                .frame(width: 1, height: 24)

            HStack(spacing: 4) {
                headerIcon("chevron.left", "Back") {
                    dismiss()
                }

                VStack(alignment: .leading, spacing: 1) {
                    Text(model.peer.name)
                        .font(.meshDisplay(13.5))
                        .foregroundStyle(MeshTheme.text)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    HStack(spacing: 4) {
                        Circle()
                            .fill(model.connected ? MeshTheme.ion : MeshTheme.coral)
                            .frame(width: 4.5, height: 4.5)
                        Text(model.connected ? "Live" : "Offline")
                            .font(.system(size: 9, weight: .medium))
                            .foregroundStyle(MeshTheme.muted)
                    }
                }
                .frame(maxWidth: 84, alignment: .leading)

                Spacer(minLength: 2)

                Rectangle()
                    .fill(MeshTheme.hairline)
                    .frame(width: 1, height: 20)

                headerIcon("arrow.clockwise", "Reconnect") {
                    onReconnect()
                }
                headerIcon(
                    keyboardVisible ? "keyboard.chevron.compact.down" : "keyboard",
                    "Keyboard"
                ) {
                    keyboardVisible.toggle()
                }
                moreMenu
            }
            .padding(.horizontal, 6)
            .opacity(headerContentVisible ? 1 : 0)
            .offset(x: headerContentVisible ? 0 : -8)
        }
        .frame(height: 56)
        .glassEffect(.regular.tint(MeshTheme.panel.opacity(0.86)), in: Capsule())
        .overlay(Capsule().strokeBorder(MeshTheme.hairline, lineWidth: 0.8))
        .shadow(color: .black.opacity(0.35), radius: 12, y: 6)
    }

    private var moreMenu: some View {
        Menu {
            Button {
                showText = true
            } label: {
                Label("Send text", systemImage: "character.cursor.ibeam")
            }
            Button {
                model.pushClipboard()
            } label: {
                Label("Send clipboard", systemImage: "doc.on.clipboard")
            }
            Button {
                model.pullClipboard()
            } label: {
                Label("Get clipboard", systemImage: "arrow.down.doc")
            }
            Button {
                showFileImporter = true
            } label: {
                Label("Send file", systemImage: "paperclip")
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(MeshTheme.text)
                .frame(width: 44, height: 44)
                .contentShape(Circle())
        }
        .menuIndicator(.hidden)
        .accessibilityLabel("More")
    }

    private func menuGlyph(size: CGFloat) -> some View {
        Image(systemName: "line.3.horizontal")
            .font(.system(size: 17, weight: .semibold))
            .foregroundStyle(MeshTheme.text)
            .frame(width: size, height: size)
            .contentShape(Rectangle())
    }

    private func toggleHeader() {
        let now = Date()
        guard now.timeIntervalSince(lastToggle) > 0.35 else { return }
        lastToggle = now

        if headerExpanded {
            withAnimation(.easeOut(duration: 0.12)) {
                headerContentVisible = false
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
                withAnimation(.spring(response: 0.5, dampingFraction: 0.8)) {
                    headerExpanded = false
                }
            }
        } else {
            // Let the touch end before the button under the finger changes.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.04) {
                withAnimation(.spring(response: 0.5, dampingFraction: 0.8)) {
                    headerExpanded = true
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.10) {
                    withAnimation(.easeOut(duration: 0.22)) {
                        headerContentVisible = true
                    }
                }
            }
        }
    }

    private func headerIcon(
        _ icon: String,
        _ label: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 15, weight: .medium))
                .frame(width: 44, height: 44)
                .contentShape(Circle())
        }
        .buttonStyle(HeaderIconStyle())
        .accessibilityLabel(label)
    }

    private func handlePinch(
        scale: CGFloat,
        center: CGPoint,
        size: CGSize,
        state: UIGestureRecognizer.State
    ) {
        switch state {
        case .began:
            pinchLastCenter = center
        case .changed:
            let nextZoom = min(max(videoZoom * scale, 1), 5)
            let delta = CGSize(
                width: center.x - pinchLastCenter.x,
                height: center.y - pinchLastCenter.y
            )
            videoOffset = clampedVideoOffset(
                CGSize(
                    width: videoOffset.width + delta.width,
                    height: videoOffset.height + delta.height
                ),
                zoom: nextZoom,
                viewSize: size
            )
            videoZoom = nextZoom
            pinchLastCenter = center
        case .ended, .cancelled, .failed:
            if videoZoom <= 1.03 {
                withAnimation(.spring(response: 0.28, dampingFraction: 0.85)) {
                    videoZoom = 1
                    videoOffset = .zero
                }
            } else {
                videoOffset = clampedVideoOffset(videoOffset, zoom: videoZoom, viewSize: size)
            }
        default:
            break
        }
    }

    private func clampedVideoOffset(_ offset: CGSize, zoom: CGFloat, viewSize: CGSize) -> CGSize {
        guard let image = model.frame, zoom > 1 else { return .zero }
        let availableW = max(viewSize.width - 16, 1)
        let availableH = max(viewSize.height - 16, 1)
        let fit = min(availableW / max(image.size.width, 1), availableH / max(image.size.height, 1))
        let fittedW = image.size.width * fit
        let fittedH = image.size.height * fit
        let maxX = max(0, (fittedW * zoom - availableW) / 2)
        let maxY = max(0, (fittedH * zoom - availableH) / 2)
        return CGSize(
            width: min(max(offset.width, -maxX), maxX),
            height: min(max(offset.height, -maxY), maxY)
        )
    }

    private var textSheet: some View {
        NavigationStack {
            ZStack {
                MeshStarfield()
                VStack(alignment: .leading, spacing: 12) {
                    MeshMicro("Send text")
                    Text("Type with the system keyboard. The text is injected as Unicode, so any language works.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(MeshTheme.muted)
                    TextField("Text to send", text: $text, axis: .vertical)
                        .lineLimit(3 ... 6)
                        .autocorrectionDisabled()
                        .font(.system(size: 14))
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
                    Spacer()
                }
                .padding(18)
            }
            .navigationTitle("Send text")
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { showText = false }
                        .foregroundStyle(MeshTheme.muted)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") {
                        model.sendText(text)
                        text = ""
                        showText = false
                    }
                    .foregroundStyle(MeshTheme.ion)
                    .disabled(text.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
        .presentationBackground(MeshTheme.ink)
    }
}

private struct HeaderIconStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(MeshTheme.text.opacity(configuration.isPressed ? 0.5 : 0.92))
            .scaleEffect(configuration.isPressed ? 0.9 : 1)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}
