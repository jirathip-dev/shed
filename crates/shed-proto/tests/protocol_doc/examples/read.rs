use serde_json::{Value, to_value};
use shed_proto::{Cursor, ReadParams, ReadResult};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(ReadParams {
            name: "build".into(),
            lines: Some(2),
            history: false,
            events: false,
            before: None,
            n: None,
            since: Some(Cursor {
                seq: 40,
                screen: 2_166_136_261,
            }),
        })
        .unwrap(),
        to_value(ReadResult {
            text: "ok 12 tests\n$".into(),
            cursor: Cursor {
                seq: 41,
                screen: 3_735_928_559,
            },
            changed: true,
            ..ReadResult::default()
        })
        .unwrap(),
    )
}
