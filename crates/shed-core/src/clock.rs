use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Now, on the monotonic clock.
#[must_use]
pub fn now() -> Instant {
    Instant::now()
}

/// Now, on tokio's clock, which a paused test runtime controls.
#[must_use]
pub fn tokio_now() -> tokio::time::Instant {
    tokio::time::Instant::now()
}

/// Whole seconds since the Unix epoch; 0 for a clock set before it.
#[must_use]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Milliseconds since the Unix epoch; 0 for a clock set before it.
#[must_use]
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Blocks the calling thread for `d`.
pub fn sleep(d: Duration) {
    std::thread::sleep(d);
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
