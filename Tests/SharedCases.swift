import Foundation

/// Tests/shared-cases.json, which the Windows core tests read too, so both apps keep the same logic.
func checkSharedCases() {
    let path = ProcessInfo.processInfo.environment["MEANTIME_SHARED_CASES"]!
    let json = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: path))) as! [String: Any]
    let rounding = json["roundForPush"] as! [[String: Any]]
    for c in rounding {
        let seconds = (c["seconds"] as! NSNumber).doubleValue, increment = c["increment"] as! Int
        let direction = RoundDirection(rawValue: c["direction"] as! String)!
        let got = roundForPush(seconds, incrementMinutes: increment, direction: direction)
        precondition(got == (c["expect"] as! NSNumber).doubleValue, "shared case roundForPush \(c) gave \(got)")
    }
    let digits = json["timeUnitValue"] as! [[String: Any]]
    for c in digits {
        let got = timeUnitValue(c["digits"] as! String, current: c["current"] as! Int, upperBound: c["upperBound"] as! Int)
        precondition(got == c["expect"] as! Int, "shared case timeUnitValue \(c) gave \(got)")
    }
    precondition(rounding.count >= 20 && digits.count >= 6, "shared cases went missing")
    print("PASS: \(rounding.count + digits.count) shared cases agree with Tests/shared-cases.json")
}
