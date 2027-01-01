use std::collections::BTreeMap;

use proptest::collection::vec;
use proptest::prelude::*;
use shed_proto::{Event, EventKind, EventsParams};

use super::{Events, Labels, RING, Reach, SWEEP, Subscriber, TEXT_RING, read_log};

const NAMES: [&str; 3] = ["a", "b", "c"];

#[derive(Debug, Clone)]
enum Op {
    Emit(usize, bool, bool, u64),
    Subscribe(Option<u64>, Option<usize>, bool),
    Take(prop::sample::Index),
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let count = prop_oneof![40 => 1_u64..4, 4 => 1_u64..400, 1 => RING - 3..RING + SWEEP];
    let emit = (0..NAMES.len(), any::<bool>(), any::<bool>(), count);
    let since = proptest::option::of(0_u64..6_000);
    let subscribe = (since, proptest::option::of(0..NAMES.len()), any::<bool>());
    vec(
        prop_oneof![
            4 => emit.prop_map(|(name, text, linked, n)| Op::Emit(name, text, linked, n)),
            1 => subscribe.prop_map(|(since, only, own)| Op::Subscribe(since, only, own)),
            2 => any::<prop::sample::Index>().prop_map(Op::Take),
        ],
        1..24,
    )
}

fn event(name: usize, text: bool) -> Event {
    let name = NAMES[name].to_owned();
    let kind = if text {
        EventKind::Text {
            text: String::new(),
            parent_call: None,
        }
    } else {
        EventKind::Killed
    };
    Event {
        seq: 0,
        labels: Labels::from([("name".to_owned(), name.clone())]),
        name,
        parent: None,
        kind,
        replay: false,
    }
}

struct Sent {
    name: usize,
    text: bool,
    linked: bool,
}

struct Reader {
    sub: Subscriber,
    cursor: u64,
    other: bool,
    only: Option<usize>,
}

fn take(reader: &mut Reader, sent: &[Sent], evicted: u64) -> Result<(), TestCaseError> {
    let last = u64::try_from(sent.len()).expect("small");
    prop_assert_eq!(
        reader.sub.missed(),
        (reader.other || evicted > reader.cursor).then_some(evicted)
    );
    reader.other = false;
    let got: Vec<u64> = reader.sub.events().iter().map(|e| e.seq).collect();
    prop_assert!(got.windows(2).all(|w| w[0] < w[1]), "in order, once");
    prop_assert!(got.iter().all(|seq| *seq > reader.cursor && *seq <= last));
    let due = |seq: u64| {
        let at = usize::try_from(seq - 1).expect("small");
        let one = &sent[at];
        let mine = reader.only.is_none_or(|n| n == one.name) && !(reader.sub.own && one.linked);
        let kept = if one.text {
            seq > last.saturating_sub(RING)
        } else {
            seq > evicted
        };
        (mine, kept)
    };
    let got: std::collections::BTreeSet<u64> = got.into_iter().collect();
    for seq in reader.cursor + 1..=last {
        let (mine, kept) = due(seq);
        prop_assert!(mine || !got.contains(&seq), "{} is not this reader's", seq);
        prop_assert!(!(mine && kept) || got.contains(&seq), "{} is lost", seq);
    }
    reader.cursor = reader.cursor.max(last);
    prop_assert_eq!(reader.sub.missed(), None);
    prop_assert!(reader.sub.events().is_empty(), "nothing twice");
    Ok(())
}

fn bounded(events: &Events) -> Result<(), TestCaseError> {
    let log = read_log(&events.log);
    let ring = usize::try_from(RING).expect("small");
    let texts = ring + usize::try_from(SWEEP).expect("small") + TEXT_RING;
    prop_assert!(log.events.len() <= ring);
    prop_assert!(log.texts.values().all(|r| r.len() <= texts));
    prop_assert_eq!(log.seq, events.seq());
    Ok(())
}

proptest! {
    #[test]
    fn prop_every_subscriber_gets_each_kept_event_once_in_order(ops in ops()) {
        let mut events = Events::default();
        let mut sent: Vec<Sent> = Vec::new();
        let mut readers: Vec<Reader> = Vec::new();
        let mut states: Vec<u64> = Vec::new();
        let ring = usize::try_from(RING).expect("small");
        let gone = |states: &[u64]| states.len().checked_sub(ring + 1).map_or(0, |i| states[i]);
        for op in ops {
            match op {
                Op::Emit(name, text, linked, n) => for _ in 0..n {
                    let before = events.seq();
                    events.push(event(name, text), linked);
                    prop_assert_eq!(events.seq(), before + 1);
                    sent.push(Sent { name, text, linked });
                    if !text {
                        states.push(events.seq());
                    }
                },
                Op::Subscribe(since, only, own) => {
                    let labels = only.map(|n| ("name".to_owned(), NAMES[n].to_owned()));
                    let labels = BTreeMap::from_iter(labels);
                    let mut sub = events.subscribe(EventsParams { labels, since });
                    sub.own = own;
                    let other = since.is_some_and(|s| s > events.seq());
                    let cursor = if other { 0 } else { since.unwrap_or(events.seq()) };
                    readers.push(Reader { sub, cursor, other, only });
                }
                Op::Take(at) if !readers.is_empty() => {
                    let at = at.index(readers.len());
                    take(&mut readers[at], &sent, gone(&states))?;
                }
                Op::Take(_) => {}
            }
            bounded(&events)?;
        }
        for reader in &mut readers {
            take(reader, &sent, gone(&states))?;
        }
    }

    #[test]
    fn prop_a_resumed_log_resets_every_older_reader(seq in 1_u64..1 << 40, since in any::<u64>()) {
        let mut events = Events::default();
        events.resume(Reach::at(seq));
        let sub = events.subscribe(EventsParams { since: Some(since), ..EventsParams::default() });
        prop_assert_eq!(sub.missed(), (since != seq).then_some(seq));
        events.push(event(0, false), false);
        prop_assert_eq!(events.seq(), seq + 1);
    }

    #[test]
    fn prop_a_killed_servers_every_event_is_behind_the_next_ones(
        steps in vec((0_u8..5, 0_u64..1 << 33), 1..60)
    ) {
        let (reach, mut disk) = Reach::at(7).saving();
        let (mut events, mut writing) = (Events::default(), None);
        events.resume(reach);
        for (step, far) in steps {
            match step {
                0 | 1 => {
                    let seq = events.reach.seq;
                    events.reach.seq = seq + far.min(disk - seq);
                    let last = events.seq();
                    events.push(event(0, false), false);
                    prop_assert_eq!(events.seq(), if last < disk { last + 1 } else { last });
                }
                2 => writing = Some(events.saving()),
                3 => if let Some(upto) = writing.take() {
                    disk = upto;
                    events.saved(upto);
                },
                _ => writing = None,
            }
            prop_assert!(events.seq() <= disk, "sent past what the file reserves");
            prop_assert!(Reach::after(Some(disk)).seq > events.seq());
        }
    }
}
