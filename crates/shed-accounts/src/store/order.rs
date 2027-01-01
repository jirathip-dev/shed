use serde::{Deserialize, Serialize};

use super::marks::Answer;
use super::{Fact, Reading};

/// The last limits of an account, by the order they began in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastLimit {
    /// The turn of the last limit that was told its reset; an older one never replaces that reset.
    pub reset_turn: u64,
    /// When the last limit was found; an older one whose reset had passed by then frees nothing.
    pub found_at: u64,
}

impl Reading {
    pub(super) fn order_limit(&mut self, turn: u64, fact: &mut Fact) {
        match fact {
            Fact::Checked(check) if check.under() == Answer::Said(true) => {
                check.saw.limits = self.limits;
            }
            Fact::Limited {
                at,
                until,
                guess,
                note,
                ..
            } => {
                let last = &mut self.last_limit;
                let passed = !*guess && self.turn > turn && *until <= last.found_at;
                if last.reset_turn > turn || passed {
                    (*guess, *note) = (true, None);
                } else if !*guess {
                    last.reset_turn = turn;
                }
                last.found_at = last.found_at.max(*at);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use shed_proto::{Usage, Window};

    use crate::store::tests::{add, provider, temp};
    use crate::store::{Began, Check, Fact, Reading, Store};

    #[derive(Debug, Clone, Copy)]
    enum Found {
        Told(u64),
        Guessed,
        Under,
    }

    const HOLD: u64 = 3_600;

    fn fact(began: &Began, found: Found) -> Fact {
        let (until, guess) = match found {
            Found::Told(secs) => (began.at + secs, false),
            Found::Guessed => (began.at + HOLD, true),
            Found::Under => {
                let window = Window {
                    id: "5h".into(),
                    used_pct: 40,
                    resets_at: None,
                };
                let usage = Usage {
                    windows: vec![window],
                    read_at: began.at,
                    extra: None,
                };
                return Fact::Checked(Check {
                    began: began.at,
                    saw: began.saw,
                    usage: Some(Ok(usage)),
                    ..Check::default()
                });
            }
        };
        Fact::Limited {
            at: began.at,
            until,
            guess,
            note: (!guess).then(|| format!("in {}", until - began.at)),
            usage: None,
        }
    }

    fn landed(store: &Store, name: &str, found: &[Found], order: &[usize]) -> Reading {
        let p = provider();
        store.add(&p, &add(name, None)).expect("added");
        let start = |(n, _): (u64, &Found)| {
            let mut began = store.began(&p, name).expect("began");
            began.at = 1_000 + 10 * n;
            began
        };
        let checks: Vec<_> = (0..).zip(found).map(start).collect();
        for &n in order {
            let fact = fact(&checks[n], found[n]);
            store.land(&p, name, &checks[n], fact).expect("landed");
        }
        store.reading(&p, name)
    }

    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    #[test]
    fn a_limit_that_lands_late_never_replaces_a_newer_reset_and_loses_none_it_alone_was_told() {
        use Found::{Guessed, Told, Under};
        let dir = temp("order-limits");
        let store = Store::beside(&dir.path().join("state.json"));
        let (hours, day) = (7_200, 86_400);
        let cases = [
            (
                [Told(hours), Told(day), Told(day)],
                Some((1_020 + day, day)),
            ),
            ([Told(hours), Told(day), Guessed], Some((1_010 + day, day))),
            (
                [Told(day), Guessed, Told(hours)],
                Some((1_020 + hours, hours)),
            ),
            (
                [Told(day), Told(hours), Guessed],
                Some((1_010 + hours, hours)),
            ),
            ([Told(day), Told(hours), Under], None),
            (
                [Told(day), Under, Told(hours)],
                Some((1_020 + hours, hours)),
            ),
            ([Under, Told(day), Guessed], Some((1_010 + day, day))),
        ];
        for (c, (found, want)) in cases.into_iter().enumerate() {
            for (o, order) in ORDERS.iter().enumerate() {
                let read = landed(&store, &format!("a{c}-{o}"), &found, order);
                let want = want.map(|(until, secs)| (until, Some(format!("in {secs}"))));
                let held = read.limited_until.map(|until| (until, read.limit_note));
                assert_eq!(held, want, "{found:?} landed as {order:?}");
            }
        }
    }

    #[test]
    fn a_late_reset_that_had_passed_when_a_newer_limit_was_found_frees_nothing() {
        let dir = temp("order-passed");
        let store = Store::beside(&dir.path().join("state.json"));
        let found = [Found::Told(5), Found::Guessed];
        for (name, order) in [("a", [0, 1]), ("b", [1, 0])] {
            let read = landed(&store, name, &found, &order);
            assert_eq!(read.limited_until, Some(1_010 + HOLD), "{order:?}");
        }
    }
}
