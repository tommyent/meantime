//! Tests/shared-cases.json, which the Mac regression run reads too, so both apps keep the same logic.
use meantime_core::RoundDirection;
use meantime_core::json::Json;
use meantime_core::math::{round_for_push, time_unit_value};

fn cases() -> Json {
    Json::parse(include_str!("../../../Tests/shared-cases.json")).expect("shared-cases.json parses")
}

fn int(j: &Json, key: &str) -> u32 {
    u32::try_from(
        j.get(key)
            .as_i64()
            .unwrap_or_else(|| panic!("{key} in {j:?}")),
    )
    .unwrap()
}

#[test]
fn round_for_push_matches_shared_cases() {
    let all = cases();
    let rounding = all.get("roundForPush").items();
    assert!(rounding.len() >= 20, "shared cases went missing");
    for c in rounding {
        let direction = RoundDirection::parse(c.get("direction").as_str().unwrap()).unwrap();
        let got = round_for_push(
            c.get("seconds").as_f64().unwrap(),
            int(c, "increment"),
            direction,
        );
        assert_eq!(got, c.get("expect").as_f64().unwrap(), "shared case {c:?}");
    }
}

#[test]
fn time_unit_value_matches_shared_cases() {
    let all = cases();
    let digits = all.get("timeUnitValue").items();
    assert!(digits.len() >= 6, "shared cases went missing");
    for c in digits {
        let got = time_unit_value(
            c.get("digits").as_str().unwrap(),
            int(c, "current"),
            int(c, "upperBound"),
        );
        assert_eq!(got, int(c, "expect"), "shared case {c:?}");
    }
}
