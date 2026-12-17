import Foundation

enum FBError: LocalizedError {
    case notConfigured
    case notLoggedIn
    case http(Int, String)
    case decode(String)
    case message(String)
    case submissionUncertain(String)

    var oauthCode: String? {
        guard case .http(_, let body) = self,
              let data = body.data(using: .utf8),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return json["error"] as? String
    }

    var errorDescription: String? {
        switch self {
        case .notConfigured: return "Add Client ID and Secret in Settings."
        case .notLoggedIn: return "Sign in to FreshBooks in Settings."
        case .http(let code, let body): return "FreshBooks \(code): \(Self.tidy(body))"
        case .decode(let s): return "Could not read FreshBooks response: \(s)"
        case .message(let s): return s
        case .submissionUncertain(let detail):
            return "FreshBooks may already have saved this entry. Check FreshBooks before pushing again; your clock has been kept. \(detail)"
        }
    }

    /// Pull a human message out of a raw error body instead of dumping JSON at the user.
    static func tidy(_ body: String) -> String {
        if let data = body.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            for key in ["message", "error_description", "error"] {
                if let s = obj[key] as? String { return s }
            }
            if let r = obj["response"] as? [String: Any],
               let errs = r["errors"] as? [[String: Any]],
               let msg = errs.first?["message"] as? String { return msg }
        }
        return String(body.prefix(200))
    }
}

struct TokenResponse: Decodable {
    var accessToken: String
    var refreshToken: String
    var expiresIn: Int

    enum CodingKeys: String, CodingKey {
        case accessToken = "access_token"
        case refreshToken = "refresh_token"
        case expiresIn = "expires_in"
    }
}

struct Identity {
    var identityId: Int
    var businessId: Int
    var accountId: String
    var businessName: String
}

actor FreshBooks {
    static let shared = FreshBooks()
    static let redirectURI = "https://127.0.0.1:8743/oauth"
    static let scopes = "user:profile:read user:clients:read user:projects:read user:billable_items:read user:time_entries:read user:time_entries:write"
    private var refreshTask: Task<Void, Error>?

    // MARK: Credentials

    var clientId: String { Secrets.read(account: "clientId") ?? "" }
    var clientSecret: String { Secrets.read(account: "clientSecret") ?? "" }

    /// Strip whitespace and accidental surrounding quotes from pasted values.
    nonisolated static func scrub(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.count >= 2, s.hasPrefix("\""), s.hasSuffix("\"") {
            s = String(s.dropFirst().dropLast())
        }
        return s.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func applyCredentials(id: String, secret: String) throws {
        let id = Self.scrub(id), secret = Self.scrub(secret)
        guard !id.isEmpty, !secret.isEmpty else { throw FBError.notConfigured }
        try Secrets.update(["clientId": id, "clientSecret": secret])
    }

    // MARK: OAuth

    func authorizeURL(state: String) throws -> URL {
        guard !clientId.isEmpty else { throw FBError.notConfigured }
        guard !state.isEmpty else { throw FBError.message("Start sign-in again.") }
        var c = URLComponents(string: "https://auth.freshbooks.com/oauth/authorize/")!
        c.queryItems = [
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "client_id", value: clientId),
            URLQueryItem(name: "redirect_uri", value: Self.redirectURI),
            URLQueryItem(name: "scope", value: Self.scopes),
            URLQueryItem(name: "state", value: state),
        ]
        guard let url = c.url else { throw FBError.message("Bad authorize URL") }
        return url
    }

    func exchangeCode(_ code: String) async throws {
        let trimmed = Self.scrub(code)
        guard !trimmed.isEmpty else { throw FBError.message("Paste the code from the browser.") }
        try save(try await tokenRequest([
            "grant_type": "authorization_code",
            "code": trimmed,
            "redirect_uri": Self.redirectURI,
        ]))
    }

    func refresh() async throws {
        // Actor methods can overlap across await; rotating tokens are single-use.
        if let refreshTask { return try await refreshTask.value }
        guard let refresh = Secrets.refresh else { throw FBError.notLoggedIn }
        try Secrets.savePendingTokens()
        let task = Task {
            do {
                try self.save(try await self.tokenRequest([
                    "grant_type": "refresh_token",
                    "refresh_token": refresh,
                    "redirect_uri": Self.redirectURI,
                ]))
            } catch {
                if let fb = error as? FBError, case .http(400, _) = fb, fb.oauthCode == "invalid_grant" {
                    try Secrets.invalidateTokens()
                    throw FBError.notLoggedIn
                }
                throw error
            }
        }
        refreshTask = task
        defer { refreshTask = nil }
        try await task.value
    }

    private func save(_ token: TokenResponse) throws {
        // Refresh tokens rotate: both must land in one place, immediately.
        try Secrets.setTokens(
            access: token.accessToken,
            refresh: token.refreshToken,
            expiry: Date().addingTimeInterval(TimeInterval(token.expiresIn))
        )
    }

    private func validAccessToken() async throws -> String {
        try Secrets.savePendingTokens()
        if let access = Secrets.access {
            // Unknown expiry: use the token optimistically — the 401 path refreshes.
            guard let expiry = Secrets.expiry else { return access }
            if expiry.timeIntervalSinceNow > 120 { return access }
        }
        try await refresh()
        guard let access = Secrets.access else { throw FBError.notLoggedIn }
        return access
    }

    private func tokenRequest(_ fields: [String: String]) async throws -> TokenResponse {
        let id = clientId, secret = clientSecret
        guard !id.isEmpty, !secret.isEmpty else { throw FBError.notConfigured }
        var body = fields
        body["client_id"] = id
        body["client_secret"] = secret
        var req = URLRequest(url: URL(string: "https://api.freshbooks.com/auth/oauth/token")!)
        req.httpMethod = "POST"
        req.setValue("Meantime/2.0", forHTTPHeaderField: "User-Agent")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, resp) = try await URLSession.shared.data(for: req)
        do {
            try throwIfBad(resp, data)
        } catch let error as FBError where error.oauthCode == "invalid_client" {
            throw FBError.message("FreshBooks rejected the app credentials. Re-copy Client ID and Secret from the developer app page, then sign in again.")
        }
        return try JSONDecoder().decode(TokenResponse.self, from: data)
    }

    // MARK: API

    func me() async throws -> Identity {
        let json = try await getJSON("https://api.freshbooks.com/auth/api/v1/users/me")
        let root = json["response"] as? [String: Any] ?? json
        guard let identityId = intValue(root["id"]) else { throw FBError.decode("identity id") }
        let memberships = root["business_memberships"] as? [[String: Any]] ?? []
        guard let mem = memberships.first else { throw FBError.message("No FreshBooks business on this user.") }
        let business = mem["business"] as? [String: Any] ?? mem
        guard let businessId = intValue(business["id"]) ?? intValue(mem["business_id"]),
              let accountId = business["account_id"] as? String ?? mem["account_id"] as? String
        else { throw FBError.decode("business membership") }
        return Identity(
            identityId: identityId,
            businessId: businessId,
            accountId: accountId,
            businessName: (business["name"] as? String) ?? ""
        )
    }

    func pullCatalog() async throws -> Catalog {
        let ident = try await me()
        let catalog = Catalog(
            clients: try await listClients(accountId: ident.accountId),
            projects: try await listProjects(businessId: ident.businessId),
            services: try await listServices(businessId: ident.businessId),
            pulledAt: Date()
        )
        try saveIdentity(ident)
        return catalog
    }

    private func saveIdentity(_ ident: Identity) throws {
        try Secrets.update([
            "identityId": String(ident.identityId), "businessId": String(ident.businessId),
            "accountId": ident.accountId, "businessName": ident.businessName,
        ])
    }

    func push(draft: TimerDraft, at now: Date) async throws -> (id: Int, seconds: TimeInterval) {
        guard let clientId = draft.clientId, let projectId = draft.projectId else {
            throw FBError.message("Pick a client and project.")
        }
        let duration = Int(draft.elapsed(at: now).rounded(.towardZero))
        guard duration >= 1 else { throw FBError.message("Nothing to push.") }
        guard Secrets.read(account: "catalogReady") == "true",
              let identityId = Secrets.read(account: "identityId").flatMap(Int.init),
              let businessId = Secrets.read(account: "businessId").flatMap(Int.init) else {
            throw FBError.message("Pull clients and projects successfully before pushing.")
        }

        let iso = ISO8601DateFormatter()
        iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        var entry: [String: Any] = [
            "is_logged": true,
            "duration": duration,
            "started_at": iso.string(from: startedAt(entryDate: draft.entryDate, duration: TimeInterval(duration), now: now)),
            "client_id": clientId,
            "project_id": projectId,
            "identity_id": identityId,
            "note": draft.note,
            "billable": draft.billable,
        ]
        if let sid = draft.serviceId { entry["service_id"] = sid }
        let json = try await postJSON("https://api.freshbooks.com/timetracking/business/\(businessId)/time_entries", body: ["time_entry": entry])
        guard let saved = json["time_entry"] as? [String: Any],
              let id = intValue(saved["id"]), let seconds = intValue(saved["duration"]), seconds >= 0 else {
            throw FBError.submissionUncertain("FreshBooks didn't confirm the saved time.")
        }
        return (id, TimeInterval(seconds))
    }

    // MARK: Paged lists

    private func listClients(accountId: String) async throws -> [FBClient] {
        var all: [FBClient] = []
        var page = 1
        while true {
            let json = try await getJSON("https://api.freshbooks.com/accounting/account/\(accountId)/users/clients?page=\(page)&per_page=100")
            let result = ((json["response"] as? [String: Any])?["result"] as? [String: Any]) ?? json
            let raw = result["clients"] as? [[String: Any]] ?? []
            all += raw.compactMap { c in
                guard let id = intValue(c["id"]) else { return nil }
                return FBClient(id: id, organization: c["organization"] as? String,
                                fname: c["fname"] as? String, lname: c["lname"] as? String,
                                visState: intValue(c["vis_state"]))
            }
            if raw.isEmpty || page >= (intValue(result["pages"]) ?? 1) { break }
            page += 1
        }
        return all.filter { $0.visState != 1 }
    }

    private func listProjects(businessId: Int) async throws -> [FBProject] {
        var all: [FBProject] = []
        var page = 1
        while true {
            let json = try await getJSON("https://api.freshbooks.com/projects/business/\(businessId)/projects?page=\(page)&per_page=100")
            let raw = json["projects"] as? [[String: Any]] ?? []
            all += raw.compactMap { p in
                guard let id = intValue(p["id"]), let title = p["title"] as? String else { return nil }
                return FBProject(id: id, title: title, clientId: intValue(p["client_id"]),
                                 complete: p["complete"] as? Bool, active: p["active"] as? Bool)
            }
            if raw.isEmpty || page >= (intValue((json["meta"] as? [String: Any])?["pages"]) ?? 1) { break }
            page += 1
        }
        return all.filter { $0.complete != true && $0.active != false }
    }

    private func listServices(businessId: Int) async throws -> [FBService] {
        var all: [FBService] = []
        var page = 1
        while true {
            let json = try await getJSON("https://api.freshbooks.com/comments/business/\(businessId)/services?page=\(page)&per_page=100")
            let raw = json["services"] as? [[String: Any]] ?? []
            all += raw.compactMap { s in
                guard let id = intValue(s["id"]), let name = s["name"] as? String else { return nil }
                return FBService(id: id, name: name, visState: intValue(s["vis_state"]))
            }
            if raw.isEmpty || page >= (intValue((json["meta"] as? [String: Any])?["pages"]) ?? 1) { break }
            page += 1
        }
        return all.filter { $0.visState != 1 }
    }

    // MARK: HTTP plumbing

    private func getJSON(_ url: String) async throws -> [String: Any] {
        try asJSON(await authorizedData(URLRequest(url: URL(string: url)!)))
    }

    private func authorizedData(_ request: URLRequest) async throws -> Data {
        var req = request
        let access = try await validAccessToken()
        req.setValue("Bearer \(access)", forHTTPHeaderField: "Authorization")
        req.setValue("Meantime/2.0", forHTTPHeaderField: "User-Agent")
        let (data, resp) = try await sendAuthorized(req)
        if let http = resp as? HTTPURLResponse, http.statusCode == 401 {
            if Secrets.access == access { try await refresh() }
            guard let renewed = Secrets.access else { throw FBError.notLoggedIn }
            req.setValue("Bearer \(renewed)", forHTTPHeaderField: "Authorization")
            let (data2, resp2) = try await sendAuthorized(req)
            try throwIfBad(resp2, data2, uncertainWrite: req.httpMethod == "POST")
            return data2
        }
        try throwIfBad(resp, data, uncertainWrite: req.httpMethod == "POST")
        return data
    }

    private func sendAuthorized(_ request: URLRequest) async throws -> (Data, URLResponse) {
        do { return try await URLSession.shared.data(for: request) }
        catch {
            if request.httpMethod == "POST" { throw FBError.submissionUncertain(error.localizedDescription) }
            throw error
        }
    }

    private func postJSON(_ url: String, body: [String: Any]) async throws -> [String: Any] {
        var req = URLRequest(url: URL(string: url)!)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let data = try await authorizedData(req)
        return data.isEmpty ? [:] : ((try? asJSON(data)) ?? [:])
    }

    private func asJSON(_ data: Data) throws -> [String: Any] {
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw FBError.decode(String(data: data, encoding: .utf8) ?? "non-json")
        }
        return obj
    }

    private func throwIfBad(_ resp: URLResponse, _ data: Data, uncertainWrite: Bool = false) throws {
        guard let http = resp as? HTTPURLResponse, !(200..<300).contains(http.statusCode) else { return }
        if uncertainWrite && (http.statusCode >= 500 || http.statusCode == 408) {
            throw FBError.submissionUncertain("FreshBooks returned HTTP \(http.statusCode).")
        }
        throw FBError.http(http.statusCode, String(data: data, encoding: .utf8) ?? "")
    }

    private func intValue(_ any: Any?) -> Int? {
        if let i = any as? Int { return i }
        if let n = any as? NSNumber { return n.intValue }
        if let s = any as? String { return Int(s) }
        return nil
    }
}
