import Foundation

/// File-backed secret store (auth.json, chmod 600) in Application Support: the Freshbos
/// address, its personal access token and the business name. A private file has none of
/// the keychain's prompts for a self-signed app; this is the same call gh and gcloud make.
enum Secrets {
    private static let lock = NSLock()
    private static var url: URL { AppSupport.dir.appendingPathComponent("auth.json") }
    private static var cache: [String: String] = {
        guard let data = try? Data(contentsOf: url) else { return [:] }
        return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }()

    static func read(account: String) -> String? {
        lock.lock(); defer { lock.unlock() }
        return cache[account]
    }

    static func update(_ values: [String: String?]) throws {
        lock.lock(); defer { lock.unlock() }
        var next = cache
        for (key, value) in values { next[key] = value }
        do {
            try JSONEncoder().encode(next).write(to: url, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        } catch {
            throw FBError.message("Couldn't save the Freshbos connection. Check disk space and permissions, then retry.")
        }
        cache = next
    }

    static var token: String? { read(account: "token") }

    /// Forgets the token, business and catalog; keeps the address so connecting again is one paste.
    static func signOut() throws {
        try update(["token": nil, "businessName": nil, "catalogReady": nil])
    }
}
