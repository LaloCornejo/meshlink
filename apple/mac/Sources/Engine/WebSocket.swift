import Foundation
import Network
import os

private let wsLog = Logger(subsystem: "com.lalocornejo.meshlink.mac", category: "websocket")

enum WebSocketError: LocalizedError {
    case closed
    case badPort(UInt16)

    var errorDescription: String? {
        switch self {
        case .closed: "The connection closed."
        case .badPort(let port): "Port \(port) is not available."
        }
    }
}

struct WebSocketMessage {
    let data: Data
    let isText: Bool
}

/// One WebSocket connection, server side.
final class WebSocketConnection: @unchecked Sendable {
    private let connection: NWConnection
    private let queue: DispatchQueue
    private let lock = NSLock()
    private var readyContinuation: CheckedContinuation<Void, Error>?
    private var readyResult: Result<Void, Error>?
    private var started = false

    init(connection: NWConnection) {
        self.connection = connection
        self.queue = DispatchQueue(label: "meshlink.ws.connection.\(UUID().uuidString)")
        connection.stateUpdateHandler = { [weak self] state in
            self?.handle(state)
        }
    }

    func start() async throws {
        try await withCheckedThrowingContinuation { continuation in
            lock.lock()
            if let result = readyResult {
                lock.unlock()
                continuation.resume(with: result)
                return
            }
            readyContinuation = continuation
            let shouldStart = !started
            started = true
            lock.unlock()
            if shouldStart {
                connection.start(queue: queue)
            }
        }
    }

    func receive() async throws -> WebSocketMessage {
        try await withCheckedThrowingContinuation { continuation in
            connection.receiveMessage { data, context, _, error in
                if let error {
                    continuation.resume(throwing: error)
                    return
                }
                guard let data else {
                    continuation.resume(throwing: WebSocketError.closed)
                    return
                }
                let metadata = context?
                    .protocolMetadata(definition: NWProtocolWebSocket.definition)
                    as? NWProtocolWebSocket.Metadata
                continuation.resume(
                    returning: WebSocketMessage(data: data, isText: metadata?.opcode == .text)
                )
            }
        }
    }

    func send(text: String) async throws {
        try await send(Data(text.utf8), opcode: .text)
    }

    func send(binary: Data) async throws {
        try await send(binary, opcode: .binary)
    }

    func close() {
        connection.cancel()
    }

    private func send(_ data: Data, opcode: NWProtocolWebSocket.Opcode) async throws {
        let metadata = NWProtocolWebSocket.Metadata(opcode: opcode)
        let context = NWConnection.ContentContext(identifier: "meshlink.ws", metadata: [metadata])
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            connection.send(
                content: data,
                contentContext: context,
                isComplete: true,
                completion: .contentProcessed { error in
                    if let error {
                        continuation.resume(throwing: error)
                    } else {
                        continuation.resume()
                    }
                }
            )
        }
    }

    private func handle(_ state: NWConnection.State) {
        switch state {
        case .ready:
            finish(.success(()))
        case .failed(let error):
            wsLog.error("connection failed: \(error.localizedDescription, privacy: .public)")
            finish(.failure(error))
        case .cancelled:
            finish(.failure(WebSocketError.closed))
        default:
            break
        }
    }

    private func finish(_ result: Result<Void, Error>) {
        lock.lock()
        if readyResult != nil {
            lock.unlock()
            return
        }
        readyResult = result
        let continuation = readyContinuation
        readyContinuation = nil
        lock.unlock()
        continuation?.resume(with: result)
    }
}

/// WebSocket listener. Each accepted connection is fully upgraded by Network.
final class WebSocketServer: @unchecked Sendable {
    private let queue = DispatchQueue(label: "meshlink.ws.server")
    private let lock = NSLock()
    private var listener: NWListener?

    var onConnection: ((WebSocketConnection) -> Void)?
    var onState: ((NWListener.State) -> Void)?

    func start(port: UInt16) throws {
        guard let endpoint = NWEndpoint.Port(rawValue: port) else {
            throw WebSocketError.badPort(port)
        }

        let parameters = NWParameters.tcp
        parameters.allowLocalEndpointReuse = true
        let websocket = NWProtocolWebSocket.Options()
        websocket.setClientRequestHandler(queue) { _, _ in
            NWProtocolWebSocket.Response(status: .accept, subprotocol: nil)
        }
        parameters.defaultProtocolStack.applicationProtocols.insert(websocket, at: 0)

        let listener = try NWListener(using: parameters, on: endpoint)
        listener.stateUpdateHandler = { [weak self] state in
            self?.onState?(state)
        }
        listener.newConnectionHandler = { [weak self] connection in
            guard let self else {
                connection.cancel()
                return
            }
            self.onConnection?(WebSocketConnection(connection: connection))
        }

        lock.lock()
        self.listener = listener
        lock.unlock()
        listener.start(queue: queue)
    }

    func stop() {
        lock.lock()
        let listener = self.listener
        self.listener = nil
        lock.unlock()
        listener?.cancel()
    }
}
