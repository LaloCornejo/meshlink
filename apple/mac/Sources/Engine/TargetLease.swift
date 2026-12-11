import Foundation

/// One controller at a time may move this Mac's pointer.
///
/// The lease is renewed by the controller. A lapsed lease stops injection
/// immediately, and the local Home shortcut revokes it outright.
final class TargetLease: @unchecked Sendable {
    enum Decision {
        case granted
        case denied(owner: String)
    }

    struct Owner {
        let peer: String
        let lease: UInt64
        var expires: Date
    }

    private struct Revoked {
        let peer: String
        let lease: UInt64
        let until: Date
    }

    private let lock = NSLock()
    private let ttl: TimeInterval = 2
    private var owner: Owner?
    private var revoked: Revoked?
    private var blocked = false

    func setBlocked(_ blocked: Bool) {
        lock.lock()
        defer { lock.unlock() }
        self.blocked = blocked
    }

    func request(peer: String, lease: UInt64) -> Decision {
        lock.lock()
        defer { lock.unlock() }
        if blocked {
            return .denied(owner: "local")
        }
        let now = Date()
        if let revoked,
           revoked.until > now,
           revoked.peer == peer,
           revoked.lease == lease
        {
            return .denied(owner: peer)
        }
        if let revoked, revoked.until <= now {
            self.revoked = nil
        }
        if let current = owner,
           current.expires > now,
           current.peer != peer
        {
            return .denied(owner: current.peer)
        }
        owner = Owner(
            peer: peer,
            lease: lease,
            expires: now.addingTimeInterval(ttl)
        )
        return .granted
    }

    func isOwner(_ peer: String) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        _ = expireLocked()
        return owner?.peer == peer
    }

    func release(peer: String, lease: UInt64) {
        lock.lock()
        defer { lock.unlock() }
        if owner?.peer == peer, owner?.lease == lease {
            owner = nil
        }
    }

    func release(peer: String) {
        lock.lock()
        defer { lock.unlock() }
        if owner?.peer == peer {
            owner = nil
        }
    }

    func revoke() -> Owner? {
        lock.lock()
        defer { lock.unlock() }
        guard let current = owner else { return nil }
        owner = nil
        revoked = Revoked(
            peer: current.peer,
            lease: current.lease,
            until: Date().addingTimeInterval(ttl)
        )
        return current
    }

    func expire() -> Owner? {
        lock.lock()
        defer { lock.unlock() }
        return expireLocked()
    }

    private func expireLocked() -> Owner? {
        guard let current = owner, current.expires <= Date() else {
            return nil
        }
        owner = nil
        return current
    }
}
