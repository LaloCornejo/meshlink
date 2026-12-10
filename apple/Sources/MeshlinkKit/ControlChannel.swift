import Foundation

/// Minimal WebSocket client for the control channel.
public actor ControlChannel {
    private var session: URLSession?
    private var task: URLSessionWebSocketTask?

    public init() {}

    public func connect(to url: URL) {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 10
        configuration.waitsForConnectivity = false
        let session = URLSession(configuration: configuration)
        let task = session.webSocketTask(with: url)
        task.resume()
        self.session = session
        self.task = task
    }

    public func send(text: String) async throws {
        guard let task else { throw ChannelError.notConnected }
        try await task.send(.string(text))
    }

    public func send(binary data: Data) async throws {
        guard let task else { throw ChannelError.notConnected }
        try await task.send(.data(data))
    }

    public func receiveBinary() async throws -> Data {
        guard let task else { throw ChannelError.notConnected }
        let message = try await task.receive()
        switch message {
        case .data(let data):
            return data
        case .string:
            throw ChannelError.unexpectedText
        @unknown default:
            throw ChannelError.unsupportedMessage
        }
    }

    public func receive() async throws -> String {
        guard let task else { throw ChannelError.notConnected }
        let message = try await task.receive()
        switch message {
        case .string(let value):
            return value
        case .data(let data):
            return String(decoding: data, as: UTF8.self)
        @unknown default:
            throw ChannelError.unsupportedMessage
        }
    }

    public func close() {
        task?.cancel(with: .normalClosure, reason: nil)
        session?.invalidateAndCancel()
        task = nil
        session = nil
    }
}

public enum ChannelError: Error {
    case notConnected
    case unsupportedMessage
    case unexpectedText
}
