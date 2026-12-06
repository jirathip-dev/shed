use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use shed_core::{clock, runner};

const TODAY_HOLDS: Duration = Duration::from_mins(1);

static TODAY: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// Today as `YYYY-MM-DD` in the machine's local time, read again at most once a minute.
#[must_use]
pub fn today() -> String {
    let mut held = TODAY.lock().unwrap_or_else(PoisonError::into_inner);
    let now = clock::now();
    if let Some((_, today)) = held
        .as_ref()
        .filter(|(at, _)| now.duration_since(*at) < TODAY_HOLDS)
    {
        return today.clone();
    }
    let out = runner::output("date", ["+%Y-%m-%d"], &[]).map(|o| o.stdout);
    let today = String::from_utf8_lossy(&out.unwrap_or_default())
        .trim()
        .to_owned();
    *held = Some((now, today.clone()));
    today
}

/// This month as `YYYY-MM` in the machine's local time.
#[must_use]
pub fn month() -> String {
    month_of(&today()).to_owned()
}

#[must_use]
pub(crate) fn month_of(day: &str) -> &str {
    day.get(..7).unwrap_or(day)
}
