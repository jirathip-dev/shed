use std::path::Path;
use std::sync::Arc;

use crate::proto::Method;
use crate::{Shared, links};

pub(crate) const METHODS: [Method; 6] = [
    Method::Hello,
    Method::Heartbeat,
    Method::State,
    Method::Emit,
    Method::SlotTake,
    Method::SlotFree,
];

pub(crate) fn listen(
    registry: &Shared,
    links: &Arc<links::Links>,
    state: &Path,
) -> std::io::Result<()> {
    let at = crate::sandbox::inside(state);
    shed_host::files::private_dir(at.parent().unwrap_or(state))?;
    let listener = crate::serve::bind(&at)?;
    let (registry, links) = (Arc::clone(registry), Arc::clone(links));
    tokio::spawn(async move { crate::serve::accept(&listener, &registry, &links, true).await });
    Ok(())
}
