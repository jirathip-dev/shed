use std::fmt::Debug;

use serde::{Serialize, de::DeserializeOwned};

mod rows {
    include!("../../generated/rows/absent.rs");
}

mod shadowed {
    include!("../../generated/rows/shadowed.rs");
}

fn said<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, text: &str) {
    assert_eq!(serde_json::to_string(value).unwrap(), text);
    assert_eq!(serde_json::from_str::<T>(text).unwrap(), *value);
}

#[test]
fn an_absent_option_is_left_out_of_a_variant_on_one_line() {
    let ended = |code| rows::Event::Ended { n: 1, code };
    said(&ended(None), r#"{"Ended":{"n":1}}"#);
    said(&ended(Some(2)), r#"{"Ended":{"n":1,"code":2}}"#);
    let renamed = rows::Event::Renamed {
        r#in: None,
        out: Vec::new(),
    };
    said(&renamed, r#"{"Renamed":{"out":[]}}"#);
}

#[test]
fn a_field_marked_null_is_sent_as_null_when_a_doc_attribute_follows_the_mark() {
    let held = rows::Marked::Held {
        code: None,
        note: None,
    };
    said(&held, r#"{"Held":{"code":null}}"#);
    let told = rows::Told {
        code: None,
        a_field_whose_type_stands_on_a_line_of_its_own_as_it_is_too_long: None,
    };
    said(&told, r#"{"code":null}"#);
    said(&rows::Kept::default(), r#"{"code":null}"#);
}

#[test]
fn an_absent_option_is_left_out_where_the_names_option_and_result_are_shadowed() {
    said(&shadowed::Plain::default(), r#"{"own":{"of":0}}"#);
    let all = shadowed::Plain {
        std: Some(1),
        core: Some(shadowed::Mood::Down),
        own: shadowed::Option { of: 2 },
    };
    said(&all, r#"{"std":1,"core":"Down","own":{"of":2}}"#);
    said(&shadowed::Mood::Up, r#""Up""#);
    said(&shadowed::Tagged::Ended { code: None }, r#"{"Ended":{}}"#);
}
