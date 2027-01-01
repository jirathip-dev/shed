use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Ended { n: u8, code: Option<i32> },
    Renamed { r#in: Option<i32>, out: Vec<u8> },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Marked {
    Held {
        #[cfg_attr(false, null)]
        #[doc = "Its code, or `null`."]
        code: Option<i32>,
        #[doc = "Not `#[cfg_attr(false, null)]`."]
        note: std::option::Option<String>,
    },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    #[cfg_attr(false, null)]
    /// Its code, or `null`.
    #[doc = "As the program said it."]
    pub code: Option<i32>,
    pub(crate) a_field_whose_type_stands_on_a_line_of_its_own_as_it_is_too_long:
        Option<std::collections::BTreeMap<String, Vec<Option<std::path::PathBuf>>>>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    #[cfg_attr(false, null)]
    #[doc = "Its code, or `null`: one, two."]
    pub code: Option<i32>,
    /// Its note.
    pub note: Option<String>,
}
