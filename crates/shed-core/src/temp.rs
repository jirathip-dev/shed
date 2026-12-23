use std::hash::{BuildHasher as _, RandomState};
use std::path::PathBuf;

pub(crate) struct Temp(pub(crate) PathBuf);

impl Temp {
    pub(crate) fn new(name: &str) -> Self {
        let salt = RandomState::new().hash_one(name);
        let dir = std::env::temp_dir().join(format!("shed-{name}-{salt:x}"));
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
