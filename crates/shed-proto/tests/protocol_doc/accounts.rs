use serde_json::{Value, json, to_value};
use shed_proto::{
    Account, AccountAdd, AccountAnswer, AccountEnd, AccountLogin, AccountMoves, AccountName,
    AccountSet, AccountState, AccountUse, EndPhase, KeyId, KeyState, Login, LoginAnswer, Method,
    ProxyKey, Relay, Stayed, TokenInfo, Usage, Window,
};

fn work() -> Account {
    Account {
        provider: "claude".into(),
        name: "work".into(),
        folder: Some("/home/user/.local/state/shed/accounts/claude/work".into()),
        adopted: false,
        state: AccountState::Ready,
        who: Some("dev@example.com".into()),
        line: "signed in · claude.ai (dev@example.com)".into(),
        drift: None,
        checked_at: Some(1_762_416_000),
        limited_until: None,
        usage: Some(Usage {
            windows: vec![Window {
                id: "5h".into(),
                used_pct: 12,
                resets_at: Some(1_762_430_400),
            }],
            read_at: 1_762_416_000,
            extra: Some(false),
        }),
        balance: None,
        spend: None,
        token: Some(TokenInfo {
            saved_at: 1_762_000_000,
            expires_at: Some(1_793_536_000),
            rejected: false,
        }),
        setup: Vec::new(),
        runs: 1,
        login: None,
        preferred: true,
        ends: Some(AccountEnd {
            on: "2027-01-01".into(),
            phase: EndPhase::Ends,
        }),
    }
}

fn named() -> Value {
    to_value(AccountName {
        provider: "claude".into(),
        name: "work".into(),
        machine: None,
    })
    .unwrap()
}

fn usage() -> (Value, Value) {
    (
        json!({"from": "2026-12-01", "to": "2026-12-07", "account": "work"}),
        json!([{"day": "2026-12-01", "provider": "claude", "account": "work", "agent": "claude-acp",
                "tokens": {"input": 120_000, "cache_read": 900_000, "cache_write": 40_000, "output": 18_000},
                "cost": {"amount": 1.42, "currency": "USD"}}]),
    )
}

pub(crate) fn example(method: Method) -> Option<(Value, Value)> {
    Some(match method {
        Method::AccountAdd => (
            to_value(AccountAdd {
                provider: "claude".into(),
                name: "work".into(),
                folder: None,
                token_file: Some("/home/user/claude-work.token".into()),
                machine: None,
            })
            .unwrap(),
            to_value(work()).unwrap(),
        ),
        Method::AccountLs => (
            json!({"provider": "claude", "machine": "box"}),
            to_value(vec![work()]).unwrap(),
        ),
        Method::AccountUsage => usage(),
        Method::AccountLogin => (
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
            })
            .unwrap(),
        ),
        Method::AccountAnswer => (
            to_value(AccountAnswer {
                provider: "claude".into(),
                name: "work".into(),
                answer: "the-code-the-page-shows".into(),
                machine: None,
            })
            .unwrap(),
            json!({}),
        ),
        Method::AccountStatus => (named(), to_value(work()).unwrap()),
        Method::AccountRm => (named(), json!({})),
        Method::ProxyKeys => (
            json!({}),
            to_value(vec![ProxyKey {
                id: "3f9a1c2e".into(),
                terminal: "box/lane-256-impl".into(),
                provider: "claude".into(),
                account: "work".into(),
                created: 1_762_416_000,
                state: KeyState::Live,
            }])
            .unwrap(),
        ),
        Method::ProxyRevoke => (
            to_value(KeyId {
                id: "3f9a1c2e".into(),
            })
            .unwrap(),
            json!({}),
        ),
        Method::ProxyRelay => (
            json!({}),
            to_value(Relay {
                port: 41_234,
                socket: "/run/user/1000/up-5e0c9a1f.sock".into(),
            })
            .unwrap(),
        ),
        Method::AccountSet => (
            to_value(AccountSet {
                provider: "claude".into(),
                name: "work".into(),
                ends: Some("2027-01-01".into()),
                machine: None,
            })
            .unwrap(),
            to_value(work()).unwrap(),
        ),
        Method::AccountUse => (
            to_value(AccountUse {
                provider: "claude".into(),
                name: Some("work".into()),
                machine: None,
            })
            .unwrap(),
            to_value(AccountMoves {
                moved: vec!["lane-1".into()],
                stayed: vec![Stayed {
                    terminal: "lane-2".into(),
                    why: "on named account home".into(),
                }],
            })
            .unwrap(),
        ),
        _ => return None,
    })
}
