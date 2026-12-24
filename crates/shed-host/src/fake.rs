use std::path::{Path, PathBuf};

use shed_proto::Provider;

use crate::Catalog;

fn fake_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../shed-host/tests/providers")
}

pub(crate) fn fake(id: &str) -> Provider {
    Catalog::load(&fake_dir())
        .0
        .by_id(id)
        .cloned()
        .unwrap_or_default()
}
