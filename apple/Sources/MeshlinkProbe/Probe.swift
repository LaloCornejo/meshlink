import Foundation
import MeshlinkKit

@main
struct MeshlinkProbe {
    static func main() {
        var args = Array(CommandLine.arguments.dropFirst())
        guard let command = args.first else {
            printUsage()
            exit(2)
        }
        args.removeFirst()

        switch command {
        case "browse":
            let seconds = value(of: "--seconds", in: args).flatMap(Double.init) ?? 5
            let browser = PeerBrowser()
            browser.start()
            RunLoop.current.run(until: Date().addingTimeInterval(seconds))
            browser.stop()
            if browser.peers.isEmpty {
                print("no peers found in \(seconds)s")
            }
            for peer in browser.peers {
                let url = peer.controlURL?.absoluteString ?? "-"
                let txt = peer.txt.map { "\($0.name) (\($0.deviceID))" } ?? "-"
                print("\(peer.name)\t\(url)\t\(peer.host)\t\(txt)")
            }

        case "echo":
            guard let rawURL = value(of: "--url", in: args), let url = URL(string: rawURL) else {
                print("missing --url ws://host:port")
                exit(2)
            }
            let text = value(of: "--text", in: args) ?? "meshlink-ping"
            echo(url: url, text: text)

        case "advertise":
            let name = value(of: "--name", in: args) ?? "meshlink swift"
            let port = value(of: "--port", in: args).flatMap(UInt16.init) ?? MeshlinkProtocol.controlPort
            let service = NetService(
                domain: "local.",
                type: MeshlinkProtocol.serviceType,
                name: name,
                port: Int32(port)
            )
            service.publish()
            print("advertising \(name) on port \(port)")
            RunLoop.current.run(until: .distantFuture)

        default:
            printUsage()
            exit(2)
        }
    }

    static func echo(url: URL, text: String) {
        let semaphore = DispatchSemaphore(value: 0)
        Task.detached {
            let channel = ControlChannel()
            let started = Date()
            do {
                await channel.connect(to: url)
                try await channel.send(text: text)
                let reply = try await channel.receive()
                let elapsed = Date().timeIntervalSince(started)
                print("reply: \(reply)")
                print(String(format: "roundtrip: %.2f ms", elapsed * 1000))
                await channel.close()
                if reply != text {
                    print("echo mismatch")
                    exit(1)
                }
            } catch {
                print("error: \(error)")
                await channel.close()
                exit(1)
            }
            semaphore.signal()
        }
        semaphore.wait()
    }

    static func value(of flag: String, in args: [String]) -> String? {
        guard let index = args.firstIndex(of: flag), index + 1 < args.count else { return nil }
        return args[index + 1]
    }

    static func printUsage() {
        print("""
        usage: meshlink-swift-probe <command>

          browse [--seconds N]
          echo --url ws://host:port [--text TEXT]
          advertise [--name NAME] [--port PORT]
        """)
    }
}
