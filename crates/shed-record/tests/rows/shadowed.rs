use serde::{Deserialize, Serialize};

pub type Result = u8;

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Option {
    pub of: Result,
}

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Plain {
    pub std: ::std::option::Option<u32>,
    pub core: ::core::option::Option<Mood>,
    #[cfg_attr(false, null)]
    pub own: Option,
}

#[cfg_attr(false, record)]
#[derive(Debug, PartialEq)]
pub enum Mood {
    Up,
    Down,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Tagged {
    Ended { code: ::std::option::Option<i32> },
}
