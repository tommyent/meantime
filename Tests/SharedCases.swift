import Foundation

/// Tests/shared-cases.json, which the Windows core tests read too, so both apps keep the same logic.
func checkSharedCases() {
    let path = ProcessInfo.processInfo.environment["MEANTIME_SHARED_CASES"]!
    let json = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: path))) as! [String: Any]
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .iso8601
    let legacy = try! decoder.decode(PersistedState.self, from: JSONSerialization.data(withJSONObject: json["legacyState"]!))
    let saved = try! JSONSerialization.jsonObject(with: JSONEncoder().encode(legacy)) as! [String: Any]
    precondition(legacy.live.accumulated == 960 && saved["roundMinutes"] == nil && saved["roundDirection"] == nil,
                 "Keep the timer and discard the old billing preferences")
    let rounding = json["roundForPush"] as! [[String: Any]]
    for c in rounding {
        let got = roundForPush((c["seconds"] as! NSNumber).doubleValue)
        precondition(got == (c["expect"] as! NSNumber).doubleValue, "shared case roundForPush \(c) gave \(got)")
    }
    let digits = json["timeUnitValue"] as! [[String: Any]]
    for c in digits {
        let got = timeUnitValue(c["digits"] as! String, current: c["current"] as! Int, upperBound: c["upperBound"] as! Int)
        precondition(got == c["expect"] as! Int, "shared case timeUnitValue \(c) gave \(got)")
    }
    precondition(rounding.count >= 10 && digits.count >= 6, "shared cases went missing")
    print("PASS: \(rounding.count + digits.count) shared cases agree with Tests/shared-cases.json")
}
