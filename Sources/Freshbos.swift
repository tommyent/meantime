import Foundation

enum FBError: LocalizedError {
    case notLoggedIn
    case http(Int, String)
    case decode(String)
    case message(String)
    case submissionUncertain(String)

    var errorDescription: String? {
        switch self {
        case .notLoggedIn: return "Connect to Freshbos in Settings."
        case .http(let code, let body): return "Freshbos \(code): \(Self.tidy(body))"
        case .decode(let s): return "Could not read Freshbos response: \(s)"
        case .message(let s): return s
        case .submissionUncertain(let detail):
            return "Freshbos may already have saved this entry. Check Freshbos before pushing again; your clock has been kept. \(detail)"
        }
    }

    /// Pull a human message out of a raw error body instead of dumping JSON at the user.
    static func tidy(_ body: String) -> String {
        if let data = body.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            for key in ["message", "error"] {
                if let s = obj[key] as? String { return s }
            }
        }
        return String(body.prefix(200))
    }
}

/// A Freshbos install, reached with a personal access token (`fbos_…`) made under
/// Settings → AI Assistants & MCP → Personal Access Tokens. Freshbos keeps FreshBooks' field names for time entries.
actor Freshbos {
    static let shared = Freshbos()

    /// Strip whitespace and accidental surrounding quotes from pasted values.
    nonisolated static func scrub(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.count >= 2, s.hasPrefix("\""), s.hasSuffix("\"") {
            s = String(s.dropFirst().dropLast())
        }
        return s.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The install's origin from what was typed: "books.example.com" or a pasted page URL.
    /// Plain http only for localhost, so the token never crosses a network unencrypted.
    nonisolated static func serverURL(_ raw: String) -> URL? {
        var s = scrub(raw)
        if !s.contains("://") { s = "https://" + s }
        guard var c = URLComponents(string: s), let scheme = c.scheme?.lowercased(),
              let host = c.host?.lowercased(), !host.isEmpty,
              scheme == "https" || (scheme == "http" && host == "localhost") else { return nil }
        c.scheme = scheme; c.host = host
        c.user = nil; c.password = nil; c.path = ""; c.query = nil; c.fragment = nil
        return c.url
    }

    /// Checks the address and token with Freshbos, then saves both. Returns the business name.
    func connect(server: String, token rawToken: String) async throws -> String {
        guard let base = Self.serverURL(server) else {
            throw FBError.message("Enter your Freshbos address, like https://books.example.com.")
        }
        let token = Self.scrub(rawToken)
        guard token.hasPrefix("fbos_") else {
            throw FBError.message("Paste a personal access token from Freshbos. It starts with fbos_.")
        }
        let session = try await getJSON("/api/auth/session", base: base, token: token)
        guard session["authenticated"] as? Bool == true else {
            throw FBError.message("Freshbos didn't accept that token. Create a new one under Settings → AI Assistants & MCP → Personal Access Tokens.")
        }
        let name = (session["business"] as? [String: Any])?["name"] as? String ?? ""
        try Secrets.update(["server": base.absoluteString, "token": token, "businessName": name, "catalogReady": nil])
        return name
    }

    // MARK: API

    func pullCatalog() async throws -> Catalog {
        // shortcut: Meantime's IDs are Int, so a non-numeric sourceId is skipped; Freshbos and FreshBooks imports issue numbers.
        let clients = try await list("clients").compactMap { c -> FBClient? in
            guard let id = intValue(c["sourceId"]) else { return nil }
            return FBClient(id: id, organization: c["organization"] as? String,
                            fname: c["firstName"] as? String, lname: c["lastName"] as? String,
                            visState: intValue(c["visibilityState"]))
        }
        let projects = try await list("projects").compactMap { p -> FBProject? in
            guard let id = intValue(p["sourceId"]), let title = p["title"] as? String else { return nil }
            return FBProject(id: id, title: title, clientId: intValue(p["clientSourceId"]),
                             complete: p["complete"] as? Bool, active: p["active"] as? Bool)
        }
        let services = try await list("services").compactMap { s -> FBService? in
            guard let id = intValue(s["sourceId"]), let name = s["name"] as? String else { return nil }
            return FBService(id: id, name: name, visState: intValue(s["visibilityState"]))
        }
        return Catalog(
            clients: clients.filter { $0.visState != 1 },
            projects: projects.filter { $0.complete != true && $0.active != false },
            services: services.filter { $0.visState != 1 },
            pulledAt: Date()
        )
    }

    func push(draft: TimerDraft, at now: Date) async throws -> (id: Int, seconds: TimeInterval) {
        guard let clientId = draft.clientId, let projectId = draft.projectId else {
            throw FBError.message("Pick a client and project.")
        }
        let duration = Int(draft.elapsed(at: now).rounded(.towardZero))
        guard duration >= 1 else { throw FBError.message("Nothing to push.") }
        guard Secrets.read(account: "catalogReady") == "true" else {
            throw FBError.message("Pull clients and projects successfully before pushing.")
        }

        // Freshbos files an entry under started_at's wall-clock date (its own timer sends no offset),
        // so send this Mac's local time; UTC would move evening time to the next day.
        let wallClock = ISO8601DateFormatter()
        wallClock.timeZone = .current
        wallClock.formatOptions = [.withFullDate, .withTime, .withDashSeparatorInDate, .withColonSeparatorInTime]
        var entry: [String: Any] = [
            "is_logged": true,
            "duration": duration,
            "started_at": wallClock.string(from: startedAt(entryDate: draft.entryDate, duration: TimeInterval(duration), now: now)),
            "client_id": clientId,
            "project_id": projectId,
            "note": draft.note,
            "billable": draft.billable,
        ]
        if let sid = draft.serviceId { entry["service_id"] = sid }
        let json = try await postJSON("/api/resources/timeEntries", body: ["time_entry": entry])
        guard let saved = json["data"] as? [String: Any],
              let id = intValue(saved["sourceId"]), let seconds = intValue(saved["duration"]), seconds >= 0 else {
            throw FBError.submissionUncertain("Freshbos didn't confirm the saved time.")
        }
        return (id, TimeInterval(seconds))
    }

    /// Every row of one resource: Freshbos returns `{"data": [...]}`, unpaged when no limit is asked for.
    private func list(_ resource: String) async throws -> [[String: Any]] {
        let json = try await getJSON("/api/resources/\(resource)")
        guard let rows = json["data"] as? [[String: Any]] else { throw FBError.decode("\(resource) list") }
        return rows
    }

    // MARK: HTTP plumbing

    private func request(_ path: String, base: URL?, token: String?) throws -> URLRequest {
        guard let base = base ?? Secrets.read(account: "server").flatMap(URL.init(string:)),
              let token = token ?? Secrets.token else { throw FBError.notLoggedIn }
        var req = URLRequest(url: base.appending(path: path))
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("Meantime/2.0", forHTTPHeaderField: "User-Agent")
        return req
    }

    private func getJSON(_ path: String, base: URL? = nil, token: String? = nil) async throws -> [String: Any] {
        try asJSON(await send(request(path, base: base, token: token)))
    }

    private func postJSON(_ path: String, body: [String: Any]) async throws -> [String: Any] {
        var req = try request(path, base: nil, token: nil)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let data = try await send(req)
        return data.isEmpty ? [:] : ((try? asJSON(data)) ?? [:])
    }

    private func send(_ req: URLRequest) async throws -> Data {
        let isPost = req.httpMethod == "POST"
        let data: Data, resp: URLResponse
        do { (data, resp) = try await URLSession.shared.data(for: req) }
        catch {
            if isPost { throw FBError.submissionUncertain(error.localizedDescription) }
            throw error
        }
        guard let http = resp as? HTTPURLResponse, !(200..<300).contains(http.statusCode) else { return data }
        // Freshbos checks the token before running anything, so a 401 saved nothing.
        if http.statusCode == 401 {
            // A revoked or expired token never comes back: forget it (keeping the address) so Settings asks for a new one.
            if req.value(forHTTPHeaderField: "Authorization") == Secrets.token.map({ "Bearer \($0)" }) {
                try Secrets.update(["token": nil])
            }
            throw FBError.message("Freshbos didn't accept the access token. Connect again in Settings.")
        }
        if isPost && (http.statusCode >= 500 || http.statusCode == 408) {
            throw FBError.submissionUncertain("Freshbos returned HTTP \(http.statusCode).")
        }
        throw FBError.http(http.statusCode, String(data: data, encoding: .utf8) ?? "")
    }

    private func asJSON(_ data: Data) throws -> [String: Any] {
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw FBError.decode(String(data: data, encoding: .utf8) ?? "non-json")
        }
        return obj
    }

    private func intValue(_ any: Any?) -> Int? {
        if let i = any as? Int { return i }
        if let n = any as? NSNumber { return n.intValue }
        if let s = any as? String { return Int(s) }
        return nil
    }
}
