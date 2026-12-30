use std::collections::BTreeMap;
use std::future::poll_fn;
use std::pin::pin;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;

use crate::host;

const FAR: Duration = Duration::from_hours(24 * 365);

/// The clock of a [`host::Host`] a test moves by hand: the real one, plus what [`Hands::advance`] added.
#[derive(Clone, Default)]
pub struct Hands(Arc<Dial>);

#[derive(Default)]
struct Dial {
    face: Mutex<Face>,
    moved: Condvar,
    told: watch::Sender<()>,
}

#[derive(Default)]
struct Face {
    ahead: Duration,
    naps: BTreeMap<u64, Until>,
    next: u64,
}

struct Until {
    at: Instant,
    ignored: bool,
}

impl Face {
    fn late(&mut self) -> impl Iterator<Item = &mut Until> {
        let now = Instant::now() + self.ahead;
        let naps = self.naps.values_mut();
        naps.filter(move |n| n.at <= now && !n.ignored)
    }
}

struct Nap<'a>(&'a Dial, u64);

impl Drop for Nap<'_> {
    fn drop(&mut self) {
        self.0.face().naps.remove(&self.1);
        self.0.moved.notify_all();
    }
}

impl Dial {
    fn face(&self) -> MutexGuard<'_, Face> {
        crate::lock(&self.face)
    }

    fn nap(&self, until: Instant) -> Nap<'_> {
        let mut face = self.face();
        let id = face.next;
        face.next += 1;
        let until = Until {
            at: until,
            ignored: false,
        };
        face.naps.insert(id, until);
        Nap(self, id)
    }

    fn wait<'a>(&self, face: MutexGuard<'a, Face>, most: Duration) -> MutexGuard<'a, Face> {
        let waited = self.moved.wait_timeout(face, most);
        waited.unwrap_or_else(PoisonError::into_inner).0
    }
}

impl Hands {
    const STEP: Duration = Duration::from_secs(1);
    const SETTLE: Duration = Duration::from_millis(5);

    /// Now, on this clock.
    #[must_use]
    pub fn now(&self) -> Instant {
        Instant::now() + self.0.face().ahead
    }

    /// When each wait on this clock ends.
    #[must_use]
    pub fn waits(&self) -> Vec<Instant> {
        self.0.face().naps.values().map(|n| n.at).collect()
    }

    /// Moves the clock on by `d` at once.
    pub fn jump(&self, d: Duration) {
        self.0.face().ahead += d;
        self.0.told.send_replace(());
        self.0.moved.notify_all();
    }

    /// Moves the clock on by `d`, a second at a time; each waits for what it ends, but once for a wait nobody polls.
    pub fn advance(&self, d: Duration) {
        let mut left = d;
        while !left.is_zero() {
            let step = left.min(Self::STEP);
            left -= step;
            self.jump(step);
            let due = Instant::now() + Self::STEP;
            let mut face = self.0.face();
            while face.late().next().is_some() {
                if Instant::now() >= due {
                    face.late().for_each(|nap| nap.ignored = true);
                    break;
                }
                face = self.0.wait(face, Self::SETTLE);
            }
            drop(face);
            std::thread::sleep(Self::SETTLE);
        }
    }
}

fn hands() -> Option<Hands> {
    host::given()?.hands().cloned()
}

fn ahead() -> Duration {
    hands().map_or(Duration::ZERO, |h| h.0.face().ahead)
}

/// Now, on the monotonic clock.
#[must_use]
pub fn now() -> Instant {
    Instant::now() + ahead()
}

/// Now, on tokio's clock, which a paused test runtime controls.
#[must_use]
pub fn tokio_now() -> tokio::time::Instant {
    tokio::time::Instant::now() + ahead()
}

fn since_epoch() -> Duration {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(Duration::ZERO, |d| d + ahead())
}

/// Whole seconds since the Unix epoch; 0 for a clock set before it.
#[must_use]
pub fn unix_now() -> u64 {
    since_epoch().as_secs()
}

/// Milliseconds since the Unix epoch; 0 for a clock set before it.
#[must_use]
pub fn unix_ms() -> u64 {
    u64::try_from(since_epoch().as_millis()).unwrap_or(u64::MAX)
}

/// Blocks the calling thread for `d`.
pub fn sleep(d: Duration) {
    let Some(hands) = hands() else {
        return std::thread::sleep(d);
    };
    let until = now() + d;
    let _nap = hands.0.nap(until);
    let mut face = hands.0.face();
    loop {
        let left = until.saturating_duration_since(Instant::now() + face.ahead);
        if left.is_zero() {
            return;
        }
        face = hands.0.wait(face, left);
    }
}

/// Waits for `d`.
pub async fn rest(d: Duration) {
    let now = tokio_now();
    rest_until(now.checked_add(d).unwrap_or(now + FAR)).await;
}

/// Waits until `at`.
pub async fn rest_until(at: tokio::time::Instant) {
    let Some(hands) = hands() else {
        return tokio::time::sleep_until(at).await;
    };
    let mut told = hands.0.told.subscribe();
    let left = || at.saturating_duration_since(tokio_now());
    let _nap = hands.0.nap(now() + left().min(FAR));
    while !left().is_zero() {
        tokio::time::timeout(left(), told.changed()).await.ok();
    }
}

/// `f` was not done in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Late;

/// What `f` gives, unless it takes longer than `d`.
pub async fn timeout<T>(d: Duration, f: impl Future<Output = T>) -> Result<T, Late> {
    let now = tokio_now();
    timeout_at(now.checked_add(d).unwrap_or(now + FAR), f).await
}

/// What `f` gives, unless it is not done at `at`.
pub async fn timeout_at<T>(
    at: tokio::time::Instant,
    f: impl Future<Output = T>,
) -> Result<T, Late> {
    if hands().is_none() {
        return tokio::time::timeout_at(at, f).await.map_err(|_| Late);
    }
    let (mut f, mut late) = (pin!(f), pin!(rest_until(at)));
    poll_fn(|cx| match f.as_mut().poll(cx) {
        std::task::Poll::Ready(done) => std::task::Poll::Ready(Ok(done)),
        std::task::Poll::Pending => late.as_mut().poll(cx).map(|()| Err(Late)),
    })
    .await
}

/// What comes over `rx` within `d`.
pub fn recv<T>(rx: &Receiver<T>, d: Duration) -> Result<T, RecvTimeoutError> {
    if hands().is_none() {
        return rx.recv_timeout(d);
    }
    let until = now() + d;
    loop {
        let left = until.saturating_duration_since(now());
        match rx.recv_timeout(left.min(Hands::SETTLE)) {
            Err(RecvTimeoutError::Timeout) if !left.is_zero() => {}
            done => return done,
        }
    }
}

/// Dropped before its time, an [`alarm`] does nothing.
pub struct Alarm {
    _off: Sender<()>,
}

/// Runs `f` after `d`, unless the [`Alarm`] is gone by then.
#[must_use]
pub fn alarm(d: Duration, f: impl FnOnce() + Send + 'static) -> Alarm {
    let (tx, rx) = channel();
    host::spawn(move || {
        if recv(&rx, d) == Err(RecvTimeoutError::Timeout) {
            f();
        }
    });
    Alarm { _off: tx }
}

/// How long a test waits on an event before it calls it lost: only a hang reaches it, never load.
pub const PATIENCE: Duration = Duration::from_mins(1);

/// Checks `done` every 20 ms until it holds (true) or `within` passes (false).
pub fn poll(within: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = now() + within;
    loop {
        if done() {
            return true;
        }
        if now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_clock_is_past_its_epoch_and_sleep_waits() {
        let secs = unix_now();
        let ms = unix_ms();
        assert!(secs > 1_700_000_000, "{secs}");
        assert!(ms / 1000 >= secs && ms / 1000 <= secs + 60, "{ms} {secs}");
        let start = now();
        sleep(Duration::from_millis(5));
        assert!(now() >= start + Duration::from_millis(5));
        assert!(poll(Duration::ZERO, || true));
        assert!(!poll(Duration::ZERO, || false));
    }

    fn run<T>(f: impl Future<Output = T>) -> T {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        runtime.enable_all().build().unwrap().block_on(f)
    }

    #[test]
    fn every_wait_of_a_host_ends_when_its_hands_move_and_no_other_hosts_does() {
        const LONG: Duration = Duration::from_mins(2);
        let hands = Hands::default();
        let real = now();
        let ends = |hands: Hands| {
            let host = host::Host::new([].into(), ("".into(), "".into()), Some(hands));
            host::within(Some(host), || {
                let (tx, ends) = channel();
                let wait = |f: fn()| {
                    let (tx, started) = (tx.clone(), now());
                    host::spawn(move || {
                        f();
                        tx.send(now() - started).ok();
                    });
                };
                wait(|| sleep(LONG));
                wait(|| run(rest(LONG)));
                wait(|| {
                    let late = timeout(LONG, std::future::pending::<()>());
                    assert_eq!(run(late), Err(Late));
                });
                wait(|| {
                    let (_tx, rx) = channel::<()>();
                    assert_eq!(recv(&rx, LONG), Err(RecvTimeoutError::Timeout));
                });
                wait(|| {
                    let (tx, rx) = channel();
                    let _alarm = alarm(LONG, move || tx.send(()).unwrap());
                    rx.recv().unwrap();
                });
                ends
            })
        };
        let (moved, still) = (ends(hands.clone()), ends(Hands::default()));
        for _ in 0..5 {
            let took = loop {
                hands.advance(Duration::from_secs(20));
                if let Ok(took) = moved.try_recv() {
                    break took;
                }
            };
            assert!(took >= LONG, "{took:?}");
        }
        assert!(still.try_recv().is_err(), "another host's clock stands");
        assert!(real.elapsed() < LONG, "{:?}", real.elapsed());
    }

    #[test]
    fn a_wait_that_nobody_polls_holds_up_one_step_of_the_clock_and_no_later_one() {
        let hands = Hands::default();
        let host = host::Host::new([].into(), ("".into(), "".into()), Some(hands.clone()));
        let started = now();
        host::within(Some(host), || {
            run(async {
                let mut left = Box::pin(rest(Duration::from_secs(1)));
                assert!(pending(left.as_mut()).await);
                hands.advance(Duration::from_secs(40));
                let took = started.elapsed();
                assert!(took >= Hands::STEP, "it had its second: {took:?}");
                assert!(took < Duration::from_secs(20), "{took:?}");
                assert_eq!(hands.waits().len(), 1);
                left.await;
                assert!(hands.waits().is_empty());
            });
        });
    }

    async fn pending(mut f: std::pin::Pin<&mut impl Future>) -> bool {
        poll_fn(|cx| std::task::Poll::Ready(f.as_mut().poll(cx).is_pending())).await
    }

    #[tokio::test]
    async fn a_timeout_gives_what_is_done_in_time_and_none_waits_for_ever() {
        assert_eq!(timeout(Duration::ZERO, async { 7 }).await, Ok(7));
        assert_eq!(timeout(Duration::MAX, async { 7 }).await, Ok(7));
    }

    #[tokio::test]
    async fn a_timeout_ends_a_future_that_always_uses_up_its_turn() {
        let lost = now() + PATIENCE;
        let busy = async {
            while now() < lost {
                tokio::task::consume_budget().await;
            }
        };
        assert_eq!(timeout(Duration::from_millis(10), busy).await, Err(Late));
    }
}
