use std::fs;
use std::path::{Path, PathBuf};

use shed_proto_machine::GrepParams;

pub struct Temp(pub PathBuf);

impl Temp {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("shed-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn put(&self, rel: &str, bytes: impl AsRef<[u8]>) -> &Self {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        self
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

pub fn params(root: &Path, pattern: &str) -> GrepParams {
    GrepParams {
        root: root.to_path_buf(),
        pattern: pattern.into(),
        ..GrepParams::default()
    }
}
