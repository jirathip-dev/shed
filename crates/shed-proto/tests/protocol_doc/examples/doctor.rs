use serde_json::{Value, to_value};
use shed_proto::{CheckStatus, DoctorCheck, DoctorParams};

pub(crate) fn example() -> (Value, Value) {
    let check = |check: &str, status, detail: &str| DoctorCheck {
        check: check.into(),
        status,
        detail: detail.into(),
    };
    let checks = vec![
        check("socket", CheckStatus::Ok, "/run/user/1000/shed/shed.sock"),
        check(
            "account",
            CheckStatus::Fail,
            "claude/work signed out; fix: shed account login claude work",
        ),
        check(
            "flows",
            CheckStatus::Warn,
            "1 stuck or unexpected flow row; see shed flow report",
        ),
    ];
    let params = DoctorParams {
        machine: Some("box".into()),
    };
    (to_value(params).unwrap(), to_value(checks).unwrap())
}
