use std::cmp::Ordering;
use std::fmt;

#[cfg(feature = "schema")]
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

/// A dotted version, `2.31.4`: compared number by number, a missing number is 0.
#[derive(Debug, Clone, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(Vec<u64>);

impl Version {
    /// The first dotted number in `text` (`supabase 2.31.4` is 2.31.4), if any.
    #[must_use]
    pub fn find(text: &str) -> Option<Self> {
        let start = text.find(|c: char| c.is_ascii_digit())?;
        let rest = text.get(start..)?;
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        rest.get(..end)?.trim_end_matches('.').parse().ok()
    }

    fn trimmed(&self) -> &[u64] {
        let zeros = self.0.iter().rev().take_while(|n| **n == 0).count();
        self.0.get(..self.0.len() - zeros).unwrap_or_default()
    }
}

impl std::str::FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let numbers: Result<Vec<u64>, _> = text.split('.').map(str::parse).collect();
        numbers
            .map(Self)
            .map_err(|_| format!("{text:?} is not a dotted version (2.0, 10)"))
    }
}

impl TryFrom<String> for Version {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<Version> for String {
    fn from(v: Version) -> Self {
        v.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u64::to_string).collect();
        f.write_str(&parts.join("."))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.trimmed() == other.trimmed()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.trimmed().cmp(other.trimmed())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for Version {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Version".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

#[cfg(kani)]
mod laws {
    use super::Version;
    use std::cmp::Ordering;

    fn any_version() -> Version {
        Version(vec![kani::any(), kani::any()])
    }

    #[kani::proof]
    #[kani::unwind(18)]
    fn version_is_a_strict_total_order_ignoring_trailing_zeros() {
        let (a, b, c) = (any_version(), any_version(), any_version());
        let ab = a.cmp(&b);
        let ba = b.cmp(&a);
        let bc = b.cmp(&c);
        let ac = a.cmp(&c);
        assert_eq!(a.cmp(&a), Ordering::Equal);
        assert_eq!(ab, ba.reverse());
        assert_eq!(a == b, ab == Ordering::Equal);
        assert_eq!(a.partial_cmp(&b), Some(ab));
        if ab != Ordering::Greater && bc != Ordering::Greater {
            assert_ne!(ac, Ordering::Greater);
        }
        if ab == Ordering::Less && bc != Ordering::Greater {
            assert_eq!(ac, Ordering::Less);
        }
        let padded = Version(vec![a.0[0], a.0[1], 0]);
        assert_eq!(a, padded);
        assert_eq!(a.cmp(&padded), Ordering::Equal);
        assert_eq!(a.cmp(&b), padded.cmp(&b));
    }
}
