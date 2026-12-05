use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    let mut set = crate::terminal::running();
    set["labels"] = json!({"issue": "7", "title": "Fix the flaky test"});
    (
        json!({"name": "build", "labels": ["title=Fix the flaky test", "role"]}),
        set,
    )
}
