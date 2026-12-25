use serde_json::{Value, to_value};
use shed_proto::{AccountLogin, Login, LoginAnswer};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(AccountLogin {
            provider: "claude".into(),
            name: "work".into(),
            remote: true,
            ..AccountLogin::default()
        })
        .unwrap(),
        to_value(Login {
            terminal: "login-claude-work".into(),
            link: Some("https://claude.ai/oauth/authorize?code=true&state=abc".into()),
            code: None,
            answer: Some(LoginAnswer::Paste),
            file_at: None,
        })
        .unwrap(),
    )
}
