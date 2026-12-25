use std::sync::Arc;

use crate::call::{Call, Reply, empty};
use crate::proto::WatchParams;
use crate::registry::Stream;
use crate::screen::Watch;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let reg = cx.reg()?;
    let p: WatchParams = cx.params()?;
    let term = Arc::clone(reg.live(&p.terminal)?);
    let redacted = reg.get(&p.terminal)?.redacted;
    cx.session.stream = Some(Stream::Screen(Watch::new(term, p.since, redacted)));
    cx.session.watching = Some(p.terminal);
    Ok(empty())
}
