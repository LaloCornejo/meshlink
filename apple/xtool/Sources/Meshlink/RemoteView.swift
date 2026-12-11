import SwiftUI
import UIKit
import UniformTypeIdentifiers

struct RemoteView: View {
    @StateObject private var model: RemoteInputModel
    @Environment(\.dismiss) private var dismiss
    @State private var keyboardVisible = true
    @State private var showText = false
    @State private var text = ""
    @State private var showFileImporter = false
    @State private var headerExpanded = false
    @State private var lastToggle = Date.distantPast
    @State private var headerContentVisible = false
    @Namespace private var headerNamespace

    private let onReconnect: () -> Void

    init(remote: RemoteSession, onReconnect: @escaping () -> Void) {
        _model = StateObject(wrappedValue: RemoteInputModel(remote: remote))
        self.onReconnect = onReconnect
    }

    var body: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .bottom) {
                if model.showsH264 {
                    H264VideoView(videoLayer: model.videoLayer)
                        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                        .padding(.horizontal, 8)
                        .padding(.top, 8)
                } else if let frame = model.frame {
                    Image(uiImage: frame)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(Color.black)
                        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                        .padding(.horizontal, 8)
                        .padding(.top, 8)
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
                    }
                )
                .background(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .fill(Color.black.opacity(model.frame == nil ? 0.035 : 0.10))
                        .overlay(
                            RoundedRectangle(cornerRadius: 18, style: .continuous)
                                .stroke(Color.white.opacity(0.07), lineWidth: 1)
                        )
                )
                .padding(.horizontal, 8)
                .padding(.top, 8)

                Text("tap to click · two fingers to scroll · hold to drag")
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
                    .padding(.bottom, 10)
                    .allowsHitTesting(false)
            }

            if keyboardVisible {
                KeyboardView(model: model)
                    .frame(height: 268)
            }
        }
        .background(Color(red: 0.03, green: 0.04, blue: 0.06).ignoresSafeArea())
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
                    menuCircle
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
                    .font(.caption)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)
                }
                .buttonStyle(.plain)
                .glassEffect(.regular.tint(.red.opacity(0.35)), in: .capsule)
            } else if let notice = model.notice {
                Text(notice)
                    .font(.caption.weight(.medium))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .glassEffect(.regular, in: .capsule)
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 8)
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
                    .fill(model.connected ? Color.green : Color.red)
                    .frame(width: 6, height: 6)
                    .overlay(
                        Circle().strokeBorder(Color.black.opacity(0.35), lineWidth: 1)
                    )
                    .shadow(
                        color: model.connected ? .green.opacity(0.6) : .red.opacity(0.6),
                        radius: 3
                    )
                    .offset(x: -13, y: 13)
            }
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.tint(.white.opacity(0.05)), in: Circle())
        .overlay(Circle().strokeBorder(.white.opacity(0.10), lineWidth: 0.5))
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
                .fill(.white.opacity(0.12))
                .frame(width: 1, height: 24)

            HStack(spacing: 4) {
                headerIcon("chevron.left", "Back") {
                    dismiss()
                }

                VStack(alignment: .leading, spacing: 1) {
                    Text(model.peer.name)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(.white.opacity(0.94))
                        .lineLimit(1)
                        .truncationMode(.tail)
                    HStack(spacing: 4) {
                        Circle()
                            .fill(model.connected ? Color.green : Color.red)
                            .frame(width: 4.5, height: 4.5)
                        Text(model.connected ? "Live" : "Offline")
                            .font(.system(size: 9, weight: .medium))
                            .foregroundStyle(.white.opacity(0.55))
                    }
                }
                .frame(maxWidth: 116, alignment: .leading)

                Spacer(minLength: 2)

                Rectangle()
                    .fill(.white.opacity(0.12))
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
            .padding(.horizontal, 8)
            .opacity(headerContentVisible ? 1 : 0)
            .offset(x: headerContentVisible ? 0 : -8)
        }
        .frame(height: 56)
        .glassEffect(.regular.tint(.white.opacity(0.05)), in: Capsule())
        .overlay(Capsule().strokeBorder(.white.opacity(0.10), lineWidth: 0.5))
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
                .foregroundStyle(.white.opacity(0.92))
                .frame(width: 34, height: 34)
                .contentShape(Circle())
        }
        .menuIndicator(.hidden)
        .accessibilityLabel("More")
    }

    private func menuGlyph(size: CGFloat) -> some View {
        Image(systemName: "line.3.horizontal")
            .font(.system(size: 17, weight: .semibold))
            .foregroundStyle(.white.opacity(0.92))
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
                .frame(width: 34, height: 34)
                .contentShape(Circle())
        }
        .buttonStyle(HeaderIconStyle())
        .accessibilityLabel(label)
    }

    private var textSheet: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 12) {
                Text("Type with the system keyboard. The text is injected as Unicode, so any language works.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                TextField("Text to send", text: $text, axis: .vertical)
                    .lineLimit(3 ... 6)
                    .textFieldStyle(.roundedBorder)
                    .autocorrectionDisabled()
                Spacer()
            }
            .padding()
            .navigationTitle("Send text")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { showText = false }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") {
                        model.sendText(text)
                        text = ""
                        showText = false
                    }
                    .disabled(text.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
    }
}

private struct HeaderIconStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(.white.opacity(configuration.isPressed ? 0.5 : 0.92))
            .scaleEffect(configuration.isPressed ? 0.9 : 1)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}
