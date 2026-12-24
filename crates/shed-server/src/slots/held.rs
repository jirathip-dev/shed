use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Notify;

use super::Line;
use crate::proto::{Slot, SlotLimits, Slots};
use crate::{clock, lock};

pub(crate) struct Held {
    line: Mutex<Line>,
    changed: Notify,
    file: PathBuf,
}

pub(crate) struct Lease {
    held: Arc<Held>,
    id: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        lock(&self.held.line).leave(self.id, clock::unix_now());
        self.held.changed.notify_waiters();
    }
}

impl Held {
    pub(crate) fn load(file: &Path) -> Arc<Self> {
        let saved = std::fs::read(file).ok();
        let limits = saved.and_then(|b| serde_json::from_slice(&b).ok());
        Arc::new(Self {
            line: Mutex::new(Line::new(limits.unwrap_or_default())),
            changed: Notify::new(),
            file: file.to_owned(),
        })
    }

    pub(crate) async fn take(self: &Arc<Self>, slot: &Slot) -> (Option<Lease>, u64) {
        let start = clock::tokio_now();
        let id = lock(&self.line).join(slot, clock::unix_now());
        let lease = Lease {
            held: Arc::clone(self),
            id,
        };
        let admitted = async {
            loop {
                let changed = self.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if lock(&self.line).running(id) {
                    return;
                }
                changed.await;
            }
        };
        let wait = Duration::from_secs(slot.wait_s);
        let admitted = shed_core::clock::timeout(wait, admitted).await.is_ok();
        let waited = (clock::tokio_now() - start).as_secs();
        (admitted.then_some(lease), waited)
    }

    pub(crate) fn limit(&self, mut limits: SlotLimits) -> std::io::Result<()> {
        limits.machine = None;
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&limits)?)?;
        std::fs::rename(&tmp, &self.file)?;
        lock(&self.line).limit(limits, clock::unix_now());
        self.changed.notify_waiters();
        Ok(())
    }

    pub(crate) fn view(&self) -> Slots {
        lock(&self.line).view()
    }
}
