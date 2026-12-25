use std::collections::BTreeMap;

macro_rules! twins {
    ($plain:item; $($item:item)*) => {
        mod by_serde {
            use super::*;
            $plain
            $(#[derive(serde::Serialize, serde::Deserialize)] $item)*
        }
        mod by_record {
            use super::*;
            $plain
            $(#[derive(shed_record::Record)] $item)*
        }
    };
}

fn four() -> u8 {
    4
}

twins! {
    impl Default for Whole {
        fn default() -> Self {
            Self { size: 7, words: vec!["w".to_owned()], end: None }
        }
    }
    ;

    #[derive(Debug, Default)]
    pub struct Plain {
        name: String,
        note: Option<String>,
        #[serde(default)]
        live: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<Mood>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        list: Vec<u16>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        flag: bool,
        #[serde(default = "four")]
        four: u8,
        #[serde(rename = "type", alias = "kindOf")]
        r#type: BTreeMap<String, f64>,
        a: Option<u8>, b: Option<u8>, c: Option<u8>, d: Option<u8>, e: Option<u8>, f: Option<u8>,
    }

    #[derive(Debug)]
    #[serde(deny_unknown_fields)]
    pub struct Strict {
        one: i64,
        #[serde(default)]
        two: Option<Whole>,
    }

    #[derive(Debug)]
    #[serde(default, deny_unknown_fields)]
    pub struct Whole {
        size: u32,
        words: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<f64>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[serde(rename_all = "snake_case")]
    pub enum Mood {
        AtRest,
        #[serde(rename = "up!")]
        Up,
    }

    #[derive(Debug)]
    #[serde(rename_all = "kebab-case")]
    pub enum Dashed { OneTwo, Three }

    #[derive(Debug)]
    #[serde(rename_all = "lowercase")]
    pub enum Lower { OneTwo, Three }

    #[derive(Debug)]
    pub enum AsIs { OneTwo, Three }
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
