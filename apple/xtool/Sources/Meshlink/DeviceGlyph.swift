import Foundation

/// Maps a target name to an Apple device symbol. The pairing record carries a
/// name, not a model, so this stays conservative and falls back to a display.
enum DeviceGlyph {
    static func symbol(for name: String) -> String {
        let value = name.lowercased()
        if value.contains("macbook") { return "macbook" }
        if value.contains("mac mini") || value.contains("macmini") { return "macmini" }
        if value.contains("mac studio") || value.contains("macstudio") { return "macstudio" }
        if value.contains("mac pro") || value.contains("macpro") { return "server.rack" }
        if value.contains("imac") { return "desktopcomputer" }
        if value.contains("windows") || value.hasSuffix("pc") || value.contains(" pc") {
            return "pc"
        }
        if value.contains("ipad") { return "ipad" }
        if value.contains("iphone") { return "iphone" }
        if value.contains("mac") { return "desktopcomputer" }
        return "display"
    }
}
