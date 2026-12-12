import AppKit

@MainActor
final class MenuBarController: NSObject, NSMenuDelegate {
    private let statusItem: NSStatusItem
    private weak var model: AppModel?

    init(model: AppModel) {
        self.model = model
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        super.init()

        if let image = NSImage(named: "Brand")?.copy() as? NSImage {
            image.size = NSSize(width: 18, height: 18)
            statusItem.button?.image = image
            statusItem.button?.imagePosition = .imageOnly
        }

        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu
        rebuild(menu)
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        rebuild(menu)
    }

    private func rebuild(_ menu: NSMenu) {
        menu.removeAllItems()

        menu.addItem(item("Open meshlink", #selector(openWindow)))
        menu.addItem(.separator())

        if let model {
            let edgeTitle: String
            switch model.edgeState {
            case .live: edgeTitle = "Stop edge control"
            case .connecting: edgeTitle = "Connecting edge…"
            case .failed: edgeTitle = "Retry edge control"
            case .idle: edgeTitle = "Start edge control"
            }
            let edge = item(edgeTitle, #selector(toggleEdge))
            edge.isEnabled = model.edgeState != .connecting
            menu.addItem(edge)

            if model.edgeState == .live {
                menu.addItem(
                    item(
                        model.screenOpen ? "Hide screen" : "Show screen",
                        #selector(toggleScreen)
                    )
                )
            }

            let target = item("Target: \(model.targetState == .live ? "live" : "offline")", nil)
            target.isEnabled = false
            menu.addItem(target)

            let login = item("Launch at login", #selector(toggleLaunchAtLogin))
            login.state = model.launchAtLogin ? .on : .off
            menu.addItem(login)
        }

        menu.addItem(.separator())
        menu.addItem(item("Quit meshlink", #selector(quit)))
    }

    private func item(_ title: String, _ action: Selector?) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        return item
    }

    @objc private func openWindow() {
        NSApp.activate(ignoringOtherApps: true)
        NSApp.windows.first?.makeKeyAndOrderFront(nil)
    }

    @objc private func toggleEdge() {
        model?.toggleEdge()
    }

    @objc private func toggleScreen() {
        guard let model else { return }
        if model.screenOpen {
            model.closeScreen()
        } else {
            model.openScreen()
        }
    }

    @objc private func toggleLaunchAtLogin() {
        guard let model else { return }
        model.setLaunchAtLogin(!model.launchAtLogin)
    }

    @objc private func quit() {
        NSApp.terminate(nil)
    }
}
