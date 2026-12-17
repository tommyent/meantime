import Foundation
import Network

/// FreshBooks redirects to HTTPS; the user switches to HTTP or pastes the redirect URL.
@MainActor
final class LoopbackOAuth {
    static let port: NWEndpoint.Port = 8744
    var onCode: ((String) -> Void)?
    private var listener: NWListener?
    private var expectedState: String?
    var boundPort: NWEndpoint.Port? { listener?.port }

    func start(state: String, port: NWEndpoint.Port = 8744) async throws {
        stop()
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: port)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        expectedState = state
        listener.newConnectionHandler = { [weak self] conn in
            MainActor.assumeIsolated {
                conn.start(queue: .main)
                DispatchQueue.main.asyncAfter(deadline: .now() + 15) { conn.cancel() }
                self?.receive(conn, state: state)
            }
        }
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            var waiting = true
            listener.stateUpdateHandler = { [weak self, weak listener] status in
                MainActor.assumeIsolated {
                    guard waiting else { return }
                    switch status {
                    case .ready:
                        waiting = false
                        listener?.stateUpdateHandler = nil
                        continuation.resume()
                    case .failed(let error):
                        waiting = false
                        listener?.stateUpdateHandler = nil
                        if self?.listener === listener { self?.stop() }
                        continuation.resume(throwing: error)
                    case .cancelled:
                        waiting = false
                        listener?.stateUpdateHandler = nil
                        continuation.resume(throwing: CancellationError())
                    default: break
                    }
                }
            }
            listener.start(queue: .main)
        }
    }

    func stop() {
        listener?.cancel()
        listener = nil
        expectedState = nil
    }

    /// The manual fallback validates the same state as the browser callback.
    func pastedCode(from raw: String) -> String? {
        guard let state = expectedState,
              let url = URLComponents(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              ["https", "http"].contains(url.scheme), url.host == "127.0.0.1", url.port == Int(Self.port.rawValue)
        else { return nil }
        return Self.code(from: url, state: state)
    }

    nonisolated static func parseCode(from request: String, state: String) -> String? {
        let words = request.components(separatedBy: "\r\n")[0].split(separator: " ")
        guard words.count == 3, words[0] == "GET", ["HTTP/1.0", "HTTP/1.1"].contains(words[2]),
              words[1].hasPrefix("/"), !words[1].hasPrefix("//"),
              let url = URLComponents(string: "http://127.0.0.1\(words[1])") else { return nil }
        return code(from: url, state: state)
    }

    nonisolated private static func code(from url: URLComponents, state: String) -> String? {
        let states = url.queryItems?.filter { $0.name == "state" } ?? []
        let codes = url.queryItems?.filter { $0.name == "code" } ?? []
        guard !state.isEmpty, url.path == "/oauth", url.fragment == nil,
              states.count == 1, states[0].value == state,
              codes.count == 1, let code = codes[0].value, !code.isEmpty else { return nil }
        return code
    }

    private func receive(_ conn: NWConnection, state: String, received: Data = Data()) {
        conn.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024 - received.count) { [weak self] chunk, _, complete, error in
            MainActor.assumeIsolated {
                guard let self, self.expectedState == state else { conn.cancel(); return }
                let data = received + (chunk ?? Data())
                if data.range(of: Data("\r\n\r\n".utf8)) == nil, !complete, error == nil, data.count < 64 * 1024 {
                    self.receive(conn, state: state, received: data)
                    return
                }
                guard let request = String(data: data, encoding: .utf8),
                      data.range(of: Data("\r\n\r\n".utf8)) != nil,
                      let code = Self.parseCode(from: request, state: state) else {
                    Self.respond(conn, status: 400, body: "<p>Invalid sign-in callback. Return to Meantime and try signing in again.</p>")
                    return
                }
                Self.respond(conn, status: 200, body: "<p>Authorization received. Return to Meantime to check that sign-in finishes.</p>")
                self.stop() // Consume this attempt before another connection can reuse it.
                self.onCode?(code)
            }
        }
    }

    private static func respond(_ conn: NWConnection, status: Int, body: String) {
        let html = "<!doctype html><html><body style='font-family:sans-serif;padding:2rem'>\(body)</body></html>"
        let packet = "HTTP/1.1 \(status) \(status == 200 ? "OK" : "Bad Request")\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\nContent-Length: \(html.utf8.count)\r\n\r\n\(html)"
        conn.send(content: Data(packet.utf8), completion: .contentProcessed { _ in conn.cancel() })
    }
}
