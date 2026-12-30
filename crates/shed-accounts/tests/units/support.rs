use std::path::PathBuf;

use shed_accounts::Store;
use shed_proto::Provider;

pub struct Temp(pub PathBuf);

impl Temp {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("shed-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

pub fn removed(store: &Store, provider: &Provider) {
    let id = store.reading(provider, "work").id;
    let gone = store.remove(provider, "work", id.as_deref());
    gone.expect("removed");
}

impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
