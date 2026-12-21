//! Tests/shared-cases.json, which the Mac regression run reads too, so both apps keep the same logic.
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
fn legacy_preferences_cannot_change_a_sixteen_minute_push() {
    use meantime_core::{AppEngine, FixedClock, PersistedState, StubScenario};
    let clock = FixedClock { offset_secs: 0 };
    let now = std::time::SystemTime::UNIX_EPOCH;
    let state = PersistedState::from_json(cases().get("legacyState"), now, &clock).unwrap();
    let stub = StubScenario::Empty.build_engine(now, &clock);
    let mut engine = AppEngine::from_parts(
        None,
        stub.secrets,
        Some(state),
        None,
        stub.catalog,
        now,
        &clock,
    );
    assert_eq!(engine.begin_push(now, false).unwrap().requested, 960.0);
}

#[test]
fn round_for_push_matches_shared_cases() {
    let all = cases();
    let rounding = all.get("roundForPush").items();
    assert!(rounding.len() >= 10, "shared cases went missing");
    for c in rounding {
        let got = round_for_push(c.get("seconds").as_f64().unwrap());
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
