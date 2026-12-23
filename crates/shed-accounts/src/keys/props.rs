use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::{Index, select};
use shed_proto::flow::{Flow, key::State};

use super::Keys;
use crate::store::tests::temp;

#[derive(Debug, Clone)]
enum Op {
    Mint(usize, bool),
    Flow(Index, State),
    Repoint(Index, usize),
}

const ACCOUNTS: [&str; 3] = ["work", "spare", "old"];

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let account = 0..ACCOUNTS.len();
    let states = select(&[State::Issued, State::InUse, State::Ended][..]);
    let op = prop_oneof![
        (account.clone(), any::<bool>()).prop_map(|(account, auto)| Op::Mint(account, auto)),
        (any::<Index>(), states).prop_map(|(at, state)| Op::Flow(at, state)),
        (any::<Index>(), account).prop_map(|(at, account)| Op::Repoint(at, account)),
    ];
    vec(op, 1..9)
}

struct Minted {
    secret: String,
    id: String,
    terminal: String,
    account: &'static str,
    auto: bool,
    ended: bool,
}

proptest! {
    #[test]
    fn prop_an_ended_key_never_signs_and_no_key_file_holds_a_secret(ops in ops()) {
        let dir = temp("keys-props");
        let keys = Keys::beside(&dir.path().join("state.json"));
        let mut minted: Vec<Minted> = Vec::new();
        for op in ops {
            match op {
                Op::Mint(account, auto) => {
                    let (terminal, account) = (format!("box/{}", minted.len()), ACCOUNTS[account]);
                    let (secret, key) = keys
                        .mint((&terminal, "r"), ("fake", account), auto)
                        .expect("minted");
                    minted.push(Minted { secret, id: key.id, terminal, account, auto, ended: false });
                }
                Op::Flow(at, state) if !minted.is_empty() => {
                    let at = at.index(minted.len());
                    if minted[at].ended {
                        continue;
                    }
                    let flow = Flow { state, since: 0, row: String::new(), stuck: None };
                    keys.flowed(&minted[at].id, &flow, None);
                    minted[at].ended = state == State::Ended;
                }
                Op::Repoint(at, account) if !minted.is_empty() => {
                    let at = at.index(minted.len());
                    let one = &mut minted[at];
                    keys.repoint(&one.terminal, ACCOUNTS[account]);
                    if !one.ended {
                        one.account = ACCOUNTS[account];
                    }
                }
                _ => {}
            }
        }
        let file = std::fs::read_to_string(dir.path().join("proxy-keys.json")).unwrap_or_default();
        let shown = format!("{:?}", keys.ls());
        for one in &minted {
            let live = keys.live(&one.secret);
            prop_assert_eq!(live.is_none(), one.ended);
            prop_assert!(live.is_none_or(|k| k.id == one.id && k.account == one.account));
            prop_assert!(!file.contains(&one.secret) && !shown.contains(&one.secret));
        }
        for account in ACCOUNTS {
            let on: Vec<&String> = minted
                .iter()
                .filter(|k| k.auto && !k.ended && k.account == account)
                .map(|k| &k.terminal)
                .collect();
            let live = keys.auto_on("fake", account);
            prop_assert_eq!(live.iter().collect::<Vec<_>>(), on);
        }
    }
}
