import Foundation
import Network

/// Bonjour discovery over `NetService`.
///
/// M0 uses `NetService` because it resolves to numeric addresses, which
/// `URLSessionWebSocketTask` needs. M1 moves discovery into `NWBrowser` and
/// dials by endpoint where it can.
public final class PeerBrowser: NSObject {
    private let browser = NetServiceBrowser()
    private var resolving: [NetService] = []
    private var seen = Set<String>()
    public private(set) var peers: [Peer] = []
    public var onChange: (([Peer]) -> Void)?

    public override init() {
        super.init()
        browser.delegate = self
    }

    public func start() {
        peers.removeAll()
        seen.removeAll()
        browser.searchForServices(ofType: MeshlinkProtocol.serviceType, inDomain: "local.")
    }

    public func stop() {
        browser.stop()
        resolving.forEach { $0.stop() }
        resolving.removeAll()
    }
}

extension PeerBrowser: NetServiceBrowserDelegate {
    public func netServiceBrowser(
        _ browser: NetServiceBrowser,
        didFind service: NetService,
        moreComing: Bool
    ) {
        resolving.append(service)
        service.delegate = self
        service.resolve(withTimeout: 4)
    }

    public func netServiceBrowser(
        _ browser: NetServiceBrowser,
        didRemove service: NetService,
        moreComing: Bool
    ) {
        peers.removeAll { $0.name == service.name }
        onChange?(peers)
    }
}

extension PeerBrowser: NetServiceDelegate {
    public func netServiceDidResolveAddress(_ sender: NetService) {
        defer { resolving.removeAll { $0 === sender } }
        guard sender.port > 0 else { return }
        let addresses = (sender.addresses ?? []).compactMap(Self.numericHost)
        let txt = Self.parseTxt(sender.txtRecordData())
        let key = "\(sender.name)|\(sender.port)"
        guard seen.insert(key).inserted else { return }
        let peer = Peer(
            id: key,
            name: sender.name,
            host: sender.hostName ?? "",
            addresses: addresses,
            port: UInt16(sender.port),
            txt: txt
        )
        peers.append(peer)
        onChange?(peers)
    }

    static func numericHost(_ data: Data) -> String? {
        data.withUnsafeBytes { raw -> String? in
            guard let base = raw.baseAddress else { return nil }
            let sockaddrPointer = base.assumingMemoryBound(to: sockaddr.self)
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            let result = getnameinfo(
                sockaddrPointer,
                socklen_t(data.count),
                &host,
                socklen_t(host.count),
                nil,
                0,
                NI_NUMERICHOST
            )
            guard result == 0 else { return nil }
            return String(cString: host)
        }
    }

    static func parseTxt(_ data: Data?) -> ServiceTxt? {
        guard let data, !data.isEmpty else { return nil }
        var pairs: [(String, String)] = []
        var index = data.startIndex
        while index < data.endIndex {
            let length = Int(data[index])
            index = data.index(after: index)
            guard length > 0, index + length <= data.endIndex else { break }
            let entry = data[index ..< index + length]
            index += length
            guard let string = String(data: entry, encoding: .utf8) else { continue }
            let parts = string.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
            if parts.count == 2 {
                pairs.append((String(parts[0]), String(parts[1])))
            }
        }
        return ServiceTxt(pairs: pairs)
    }
}
