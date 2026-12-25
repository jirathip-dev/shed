use std::fmt;

use shed_proto_flow::flow::account::State;

use crate::{Account, Drift};

/// A login error a session on an account reported, as the account's `line` says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthError {
    /// The session.
    pub session: String,
    /// When it reported it, in unix seconds.
    pub at: u64,
}

const AUTH: &str = "auth required (session ";

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{AUTH}{}, at {})", self.session, self.at)
    }
}

impl AuthError {
    /// The error `line` says; none when it says something else.
    #[must_use]
    pub fn read(line: &str) -> Option<Self> {
        let said = line.strip_prefix(AUTH)?.strip_suffix(')')?;
        let (session, at) = said.rsplit_once(", at ")?;
        Some(Self {
            session: session.to_owned(),
            at: at.parse().ok()?,
        })
    }
}

impl Account {
    /// Whether its two copies differ and its login is not shown to work, so it needs a login.
    #[must_use]
    pub fn drifted(&self) -> bool {
        let works = (self.flow.as_ref()).is_some_and(|f| f.state != State::SignedOut);
        self.drift == Some(Drift::Drifted) && !works
    }
}

#[cfg(test)]
mod tests {
    use super::AuthError;

    #[test]
    fn a_login_error_s_line_reads_back() {
        let error = AuthError {
            session: "a, at 5".into(),
            at: 1_798_181_948,
        };
        let line = error.to_string();
        assert_eq!(line, "auth required (session a, at 5, at 1798181948)");
        assert_eq!(AuthError::read(&line), Some(error));
        for other in ["in", "auth required", "auth required (session s, at noon)"] {
            assert_eq!(AuthError::read(other), None, "{other}");
        }
    }
}
