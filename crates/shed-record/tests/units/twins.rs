use std::collections::BTreeMap;

use crate::by_serde;

mod by_record {
    include!("../../generated/by_record.rs");
}

fn said<T: serde::de::DeserializeOwned + serde::Serialize + std::fmt::Debug>(text: &str) -> String {
    let once = |read: serde_json::Result<T>| match read {
        Ok(value) => format!("{value:?} {}", serde_json::to_string(&value).unwrap()),
        Err(why) => why.to_string(),
    };
    let tree = serde_json::from_str(text).and_then(serde_json::from_value);
    format!("{} / {}", once(serde_json::from_str(text)), once(tree))
}

macro_rules! same {
    ($type:ident: $($text:expr),* $(,)?) => {
        $(assert_eq!(said::<by_record::$type>($text), said::<by_serde::$type>($text), "{}", $text);)*
    };
}

#[test]
fn a_struct_reads_and_writes_as_serdes_derive_does() {
    same!(Plain:
        r#"{"name":"n","flag":true,"type":{"x":1.5}}"#,
        r#"{"name":"n","note":null,"live":true,"kind":"at_rest","list":[1,2],"flag":false,"four":9,"kindOf":{},"f":3,"more":[{"deep":1}]}"#,
        r#"{"name":"n","na\u006de":"m","flag":true,"type":{}}"#,
        r#"{"type":{},"kindOf":{},"name":"n","flag":true}"#,
        r#"{"flag":true,"type":{}}"#,
        r#"{"name":"n","type":{}}"#,
        r#"{"name":"n","flag":true}"#,
        r#"{"name":1,"flag":true,"type":{}}"#,
        r#"{"name":"n","flag":true,"type":{},"list":[70000]}"#,
        r#"{"name":"n","flag":true,"type":{},"kind":"no"}"#,
        r#"["n",null,true,"up!",[3],true,1,{},1,2,3,4,5,6]"#,
        "\"text\"", "7", "null", "{", "",
    );
}

#[test]
fn a_strict_struct_and_a_whole_default_match() {
    same!(Strict:
        r#"{"one":-1}"#,
        r#"{"one":-1,"two":{}}"#,
        r#"{"one":-1,"two":{"size":1,"words":[],"end":0.1}}"#,
        r#"{"one":-1,"two":null}"#,
        r#"{"one":-1,"three":3}"#,
        r#"{"one":-1,"two":{"sise":1}}"#,
        r#"{"one":1.5}"#,
        r#"[1,{"size":2}]"#,
        "[1]",
    );
    same!(Whole: "{}", "[]", "[3]", r#"{"words":["a"]}"#, r#"{"end":null}"#);
}

#[test]
fn a_unit_enum_matches_in_every_case() {
    same!(Mood: r#""at_rest""#, r#""up!""#, r#""Up""#, r#"{"at_rest":null}"#, r#"{"at_rest":1}"#, "1", "null", "[]");
    same!(Dashed: r#""one-two""#, r#""three""#, r#""one_two""#);
    same!(Lower: r#""onetwo""#, r#""three""#);
    same!(AsIs: r#""OneTwo""#, r#""Three""#);
    let keyed = |text| {
        let ours: Result<BTreeMap<by_record::Mood, u8>, _> = serde_json::from_str(text);
        serde_json::to_string(&ours.unwrap()).unwrap()
    };
    assert_eq!(keyed(r#"{"up!":2}"#), r#"{"up!":2}"#);
}

#[test]
fn an_empty_name_matches() {
    same!(Unnamed: r#"{"":1}"#, r#"{"":1,"two":2}"#, r#"{"one":1}"#, r#"{"":1,"":2}"#, "{}", "[1]");
    same!(Aliased: r#"{"":1}"#, r#"{"old":1}"#, r#"{"one":1}"#, r#"{"":1,"old":2}"#, "{}");
    same!(Apart: r#"{"":1,"2":2}"#, r#"{"old":1,"second":2}"#, r#"{"one":1,"two":2}"#, r#"{"2":1,"second":2}"#);
    same!(Blank: r#""""#, r#""Full""#, r#""Empty""#, r#"{"":null}"#);
}

#[test]
fn a_literal_in_a_type_matches() {
    same!(Literals: r#"{"tag":[1,2,3],"lines":[1,2,3,4,5,6,7,8,9,10,11,12,13,14]}"#, r#"{"tag":[1,2]}"#);
}
