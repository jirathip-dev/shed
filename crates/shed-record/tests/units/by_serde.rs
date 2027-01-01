use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

fn four() -> u8 {
    4
}

impl Default for Whole {
    fn default() -> Self {
        Self {
            size: 7,
            words: vec!["w".to_owned()],
            end: None,
        }
    }
}

#[cfg_attr(false, record)]
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Plain {
    name: String,
    #[cfg_attr(false, null)]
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
    #[cfg_attr(false, null)]
    a: Option<u8>,
    #[cfg_attr(false, null)]
    b: Option<u8>,
    #[cfg_attr(false, null)]
    c: Option<u8>,
    #[cfg_attr(false, null)]
    d: Option<u8>,
    #[cfg_attr(false, null)]
    e: Option<u8>,
    #[cfg_attr(false, null)]
    f: Option<u8>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strict {
    one: i64,
    #[serde(default)]
    #[cfg_attr(false, null)]
    two: Option<Whole>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Whole {
    size: u32,
    words: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<f64>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    AtRest,
    #[serde(rename = "up!")]
    Up,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dashed {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lower {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
pub enum AsIs {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unnamed {
    #[serde(rename = "")]
    one: u8,
    #[serde(default)]
    two: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
pub struct Aliased {
    #[serde(alias = "", alias = "old")]
    one: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
pub struct Apart {
    #[serde(alias = "", alias = "old")]
    one: u8,
    #[serde(default, alias = "second", alias = "2")]
    two: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
pub enum Blank {
    #[serde(rename = "")]
    Empty,
    Full,
}

#[cfg_attr(false, record)]
#[derive(Debug, Serialize, Deserialize)]
pub struct Literals {
    tag: [u8; "tag".len()],
    lines: [u8; "a  b
        c"
    .len()],
}
