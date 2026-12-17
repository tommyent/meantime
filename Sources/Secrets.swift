import Foundation
import Security

/// File-backed secret store (auth.json, chmod 600) in Application Support.
/// Replaced the login keychain: with a self-signed app, every keychain mood —
/// an ACL prompt answered "Deny", a mistrusted rebuild, a lost write during
/// token rotation — surfaced to the user as "sign in again". A private file
/// has no moods. Tokens are scoped to one personal FreshBooks account on a
/// single-user Mac; this is the same call gh and gcloud make.
enum Secrets {
    private static let lock = NSLock()
    private static var url: URL { AppSupport.dir.appendingPathComponent("auth.json") }
    private static var cache: [String: String] = initialLoad()
    private static var tokensNeedSaving = false

    // MARK: Core

    static func read(account: String) -> String? {
        lock.lock(); defer { lock.unlock() }
        return cache[account]
    }

    static func update(_ values: [String: String?]) throws {
        lock.lock(); defer { lock.unlock() }
        var next = cache
        for (key, value) in values { next[key] = value }
        try save(next)
        cache = next
        tokensNeedSaving = false
    }

    // Tokens rotate together — one call site, one atomic write.
    static func setTokens(access: String, refresh: String, expiry: Date) throws {
        lock.lock(); defer { lock.unlock() }
        cache["access"] = access
        cache["refresh"] = refresh
        cache["expiry"] = String(expiry.timeIntervalSince1970)
        // Rotated tokens cannot be recovered from the server. Keep them in memory
        // on a failed write, report it, and retry persistence before any API call.
        tokensNeedSaving = true
        do {
            try save(cache)
            tokensNeedSaving = false
        } catch {
            throw FBError.message("Couldn't save new sign-in tokens. Keep Meantime open, check disk permissions, then retry.")
        }
    }

    static func savePendingTokens() throws {
        lock.lock(); defer { lock.unlock() }
        guard tokensNeedSaving else { return }
        try save(cache)
        tokensNeedSaving = false
    }

    static var access: String? { read(account: "access") }
    static var refresh: String? { read(account: "refresh") }
    static var expiry: Date? {
        guard let s = read(account: "expiry"), let t = TimeInterval(s) else { return nil }
        return Date(timeIntervalSince1970: t)
    }

    static func clearTokens() throws {
        try update(["access": nil, "refresh": nil, "expiry": nil,
                    "identityId": nil, "businessId": nil, "accountId": nil,
                    "businessName": nil, "catalogReady": nil])
    }

    /// A revoked token must stop being used even if writing its removal fails.
    static func invalidateTokens() throws {
        lock.lock(); defer { lock.unlock() }
        cache["access"] = nil
        cache["refresh"] = nil
        cache["expiry"] = nil
        tokensNeedSaving = true
        try save(cache)
        tokensNeedSaving = false
    }

    // MARK: Storage

    private static func initialLoad() -> [String: String] {
        if let data = try? Data(contentsOf: url),
           var dict = try? JSONDecoder().decode([String: String].self, from: data) {
            // Heal a partial keychain migration: an access token with no refresh
            // token dies at expiry. Retry the one item that didn't come across.
            if dict["access"] != nil, dict["refresh"] == nil, let r = keychainRead("refresh") {
                dict["refresh"] = r
                try? save(dict)
            }
            return dict
        }
        return migrateFromKeychain()
    }

    private static func save(_ dict: [String: String]) throws {
        do {
            try JSONEncoder().encode(dict).write(to: url, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        } catch {
            throw FBError.message("Couldn't save sign-in details. Check disk space and permissions, then retry.")
        }
    }

    // MARK: One-time migration from the old login-keychain items

    private static func migrateFromKeychain() -> [String: String] {
        var dict: [String: String] = [:]
        for key in ["clientId", "clientSecret", "access", "refresh", "expiry",
                    "identityId", "businessId", "accountId", "businessName"] {
            if let v = keychainRead(key) { dict[key] = v }
        }
        if !dict.isEmpty { try? save(dict) }
        return dict
    }

    private static func keychainRead(_ account: String) -> String? {
        let q: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "com.maa.meantime",
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }
}
