import Foundation
import MeshlinkKit
import Security

/// Identity seed in the Keychain. One identity per install.
enum IdentityStore {
    private static let service = "com.lalocornejo.meshlink"
    private static let account = "identity.seed"

    static func loadOrCreate() throws -> Identity {
        if let seed = read() {
            return try Identity(seed: seed)
        }
        var bytes = [UInt8](repeating: 0, count: 32)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else {
            throw KeychainError.random
        }
        let seed = Data(bytes)
        try write(seed)
        return try Identity(seed: seed)
    }

    private static func baseQuery() -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
    }

    private static func read() -> Data? {
        var query = baseQuery()
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess else {
            return nil
        }
        return result as? Data
    }

    private static func write(_ data: Data) throws {
        SecItemDelete(baseQuery() as CFDictionary)
        var attributes = baseQuery()
        attributes[kSecValueData as String] = data
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(attributes as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw KeychainError.status(status)
        }
    }
}

enum KeychainError: LocalizedError {
    case random
    case status(OSStatus)

    var errorDescription: String? {
        switch self {
        case .random:
            return "The system random source failed."
        case .status(let status):
            return "Keychain error \(status)."
        }
    }
}
