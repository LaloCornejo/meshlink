import SwiftUI

struct RemoteView: View {
    @StateObject private var model: RemoteInputModel
    @State private var keyboardVisible = true
    @State private var showText = false
    @State private var text = ""

    init(remote: RemoteSession) {
        _model = StateObject(wrappedValue: RemoteInputModel(remote: remote))
    }

    var body: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .bottom) {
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
                    RoundedRectangle(cornerRadius: 18)
                        .fill(Color.white.opacity(0.04))
                        .overlay(
                            RoundedRectangle(cornerRadius: 18)
                                .stroke(Color.white.opacity(0.08), lineWidth: 1)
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
        .navigationTitle(model.peer.name)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button {
                    keyboardVisible.toggle()
                } label: {
                    Image(systemName: keyboardVisible ? "keyboard.chevron.compact.down" : "keyboard")
                }
                Button {
                    showText = true
                } label: {
                    Image(systemName: "character.cursor.ibeam")
                }
            }
        }
        .onKeyPress(phases: [.down, .up]) { press in
            model.hardwareKey(press) ? .handled : .ignored
        }
        .sheet(isPresented: $showText) {
            textSheet
        }
        .onDisappear {
            model.stop()
        }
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
