use std::sync::{Arc, PoisonError};

use shed_proto::{EventsParams, PROTOCOL};
use tokio::sync::Notify;

use super::{Events, RING, Subscriber};

const RESERVE: u64 = 1 << 32;

/// How far an event log has come, and how far the state file lets it go: it sends no event past what a saved file reserves, so the next server's log, which starts past that, goes on past every event sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// The last event's `seq`.
    pub seq: u64,
    asked: u64,
    upto: u64,
}

impl Default for Reach {
    fn default() -> Self {
        Self::at(0)
    }
}

impl Reach {
    /// A log that goes on at exactly `seq`; no client may read it before a state file with its [`Self::saving`] is written.
    #[must_use]
    pub const fn at(seq: u64) -> Self {
        let upto = seq.saturating_add(RESERVE);
        Self {
            seq,
            asked: upto,
            upto,
        }
    }

    /// The log of a server whose predecessor left `saved` in the state file: past every event that one may have sent, also one from before a file reserved any.
    #[must_use]
    pub fn after(saved: Option<u64>) -> Self {
        Self::at(saved.map_or(0, |seq| seq.saturating_add(RING)))
    }

    /// The log after one more event, and whether the state file has to be saved now; `None` when nothing is reserved for it.
    #[must_use]
    pub fn pushed(self) -> Option<(Self, bool)> {
        if self.seq >= self.upto {
            return None;
        }
        let seq = self.seq.saturating_add(1);
        let due = self.asked.saturating_sub(seq) <= RESERVE / 2;
        let asked = if due {
            seq.saturating_add(RESERVE)
        } else {
            self.asked
        };
        Some((Self { seq, asked, ..self }, due))
    }

    /// The log while the state file is saved with the `seq` it returns.
    #[must_use]
    pub fn saving(self) -> (Self, u64) {
        let asked = self.seq.saturating_add(RESERVE);
        (Self { asked, ..self }, asked)
    }

    /// The log once a state file with `upto` is written.
    #[must_use]
    pub fn saved(self, upto: u64) -> Self {
        let upto = self.upto.max(upto);
        Self { upto, ..self }
    }

    /// Where a client that read up to `since` goes on, and whether that is another log's `seq`.
    #[must_use]
    pub fn cursor(self, since: Option<u64>) -> (u64, bool) {
        match since {
            None => (self.seq, false),
            Some(since) if since > self.seq => (0, true),
            Some(since) => (since, false),
        }
    }
}

impl Events {
    /// Told when half of what the state file reserves is used, and the file has to be saved again.
    #[must_use]
    pub fn due(&self) -> Arc<Notify> {
        Arc::clone(&self.due)
    }

    #[must_use]
    pub fn seq(&self) -> u64 {
        self.reach.seq
    }

    /// The `seq` for the state file, which is being saved: the last one this log may come to.
    pub fn saving(&mut self) -> u64 {
        let (reach, upto) = self.reach.saving();
        self.reach = reach;
        upto
    }

    /// A state file with `upto` from [`Self::saving`] is written.
    pub fn saved(&mut self, upto: u64) {
        self.reach = self.reach.saved(upto);
    }

    pub fn resume(&mut self, reach: Reach) {
        let mut log = self.log.write().unwrap_or_else(PoisonError::into_inner);
        self.reach = reach;
        (log.seq, log.evicted) = (reach.seq, reach.seq);
    }

    pub fn subscribe(&mut self, p: EventsParams) -> Subscriber {
        let (cursor, other) = self.reach.cursor(p.since);
        Subscriber {
            log: Arc::clone(&self.log),
            cursor,
            other,
            filter: p.labels,
            last: self.last.subscribe(),
            own: false,
            protocol: Some(PROTOCOL),
        }
    }
}

#[cfg(kani)]
mod laws {
    use super::*;

    #[derive(Clone, Copy)]
    struct Server {
        reach: Reach,
        disk: u64,
        writing: Option<u64>,
    }

    impl Server {
        fn holds(self) -> bool {
            let Reach { seq, upto, .. } = self.reach;
            let reserves = |file: u64| file <= seq + RESERVE;
            let writes = |file: u64| file >= self.disk && reserves(file);
            seq <= upto
                && upto <= self.disk
                && reserves(self.disk)
                && self.writing.is_none_or(writes)
        }
    }

    fn any_server() -> Server {
        let seq = kani::any_where(|s| *s < u64::MAX - 4 * RESERVE);
        let server = Server {
            reach: Reach {
                seq,
                asked: kani::any(),
                upto: kani::any(),
            },
            disk: kani::any(),
            writing: kani::any(),
        };
        kani::assume(server.holds());
        server
    }

    #[kani::proof]
    fn a_new_server_goes_on_past_every_event_of_the_killed_one() {
        let begun = Reach::at(kani::any_where(|s| *s < u64::MAX - 4 * RESERVE));
        let (reach, disk) = begun.saving();
        let writing = None;
        assert!(
            Server {
                reach,
                disk,
                writing
            }
            .holds()
        );
        let mut server = any_server();
        match kani::any::<u8>() {
            0 => {
                if let Some((reach, _)) = server.reach.pushed() {
                    assert_eq!(reach.seq, server.reach.seq + 1);
                    server.reach = reach;
                }
            }
            1 => {
                let (reach, file) = server.reach.saving();
                (server.reach, server.writing) = (reach, Some(file));
            }
            2 => {
                if let Some(file) = server.writing.take() {
                    server.disk = file;
                    server.reach = server.reach.saved(file);
                }
            }
            3 => server.disk = server.writing.take().unwrap_or(server.disk),
            _ => server.writing = None,
        }
        assert!(server.holds());
        assert!(Reach::after(Some(server.disk)).seq >= server.reach.seq);
    }

    #[kani::proof]
    fn a_client_of_another_log_starts_over() {
        let reach = Reach::at(kani::any());
        let since: Option<u64> = kani::any();
        let (cursor, other) = reach.cursor(since);
        assert!(cursor <= reach.seq);
        match since {
            None => assert!(cursor == reach.seq && !other),
            Some(since) => {
                assert_eq!(other, since > reach.seq);
                assert_eq!(cursor, if other { 0 } else { since });
            }
        }
    }
}
