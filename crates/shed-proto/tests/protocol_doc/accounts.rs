use serde_json::{Value, to_value};
use shed_proto::flow::Flow;
use shed_proto::{
    Account, AccountEnd, AccountName, AccountState, EndPhase, TokenInfo, Usage, Window,
};

pub(crate) fn work() -> Account {
    Account {
        provider: "claude".into(),
        name: "work".into(),
        folder: Some("/home/user/.local/state/shed/accounts/claude/work".into()),
        state: AccountState::Ready,
        flow: Some(Flow {
            state: shed_proto::flow::account::State::SignedIn,
            since: 1_762_416_000,
            row: "A1".into(),
            stuck: None,
        }),
        who: Some("dev@example.com".into()),
        line: "signed in · claude.ai (dev@example.com)".into(),
        checked_at: Some(1_762_416_000),
        usage: Some(Usage {
            windows: vec![Window {
                id: "5h".into(),
                used_pct: 12,
                resets_at: Some(1_762_430_400),
            }],
            read_at: 1_762_416_000,
            extra: Some(false),
        }),
        token: Some(TokenInfo {
            saved_at: 1_762_000_000,
            expires_at: Some(1_793_536_000),
            rejected: false,
        }),
        runs: 1,
        preferred: true,
        ends: Some(AccountEnd {
            on: "2027-01-01".into(),
            phase: EndPhase::Ends,
        }),
        ..Account::default()
    }
}

pub(crate) fn named() -> Value {
    to_value(AccountName {
        provider: "claude".into(),
        name: "work".into(),
        machine: None,
    })
    .unwrap()
}
