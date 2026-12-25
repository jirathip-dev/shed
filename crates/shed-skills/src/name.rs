use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

/// A skill's name: lowercase letters, digits and `-`, not starting with `-`; safe to join into a path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

impl FromStr for Name {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Error> {
        let ok = !s.is_empty()
            && !s.starts_with('-')
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if ok {
            Ok(Self(s.to_owned()))
        } else {
            Err(Error::Name(s.to_owned()))
        }
    }
}

impl TryFrom<String> for Name {
    type Error = Error;

    fn try_from(s: String) -> Result<Self, Error> {
        s.parse()
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

impl AsRef<str> for Name {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(kani)]
mod laws {
    use super::Name;
    use std::str::FromStr as _;

    #[kani::proof]
    #[kani::unwind(5)]
    fn skill_name_is_path_and_flag_safe_and_roundtrips() {
        let raw: [u8; 3] = kani::any();
        let len: usize = kani::any_where(|n| *n <= 3);
        let Ok(text) = std::str::from_utf8(&raw[..len]) else {
            return;
        };
        let valid = len > 0
            && raw[0] != b'-'
            && raw[..len]
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
        match Name::from_str(text) {
            Ok(name) => {
                assert!(valid);
                let bytes = name.as_ref().as_bytes();
                assert!(!bytes.is_empty() && bytes[0] != b'-');
                assert!(
                    bytes
                        .iter()
                        .all(|&b| b != b'/' && b != b'\\' && b != b'.' && b != 0)
                );
                assert_eq!(Name::from_str(name.as_ref()).ok(), Some(name));
            }
            Err(_) => assert!(!valid),
        }
    }
}
