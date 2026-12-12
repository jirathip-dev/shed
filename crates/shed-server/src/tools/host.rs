use std::collections::BTreeSet;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

pub(crate) trait Look {
    fn secret(&self, name: &str) -> bool;
    fn env(&self, name: &str) -> bool;
    fn program(&self, command: &str) -> bool;
}

pub(crate) struct Host {
    secrets: BTreeSet<String>,
    path: Option<OsString>,
}

impl Host {
    pub(crate) fn new(secrets: BTreeSet<String>) -> Self {
        Self {
            secrets,
            path: crate::config::var_os("PATH"),
        }
    }
}

fn runs(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

impl Look for Host {
    fn secret(&self, name: &str) -> bool {
        self.secrets.contains(name)
    }

    fn env(&self, name: &str) -> bool {
        crate::config::var_os(name).is_some_and(|v| !v.is_empty())
    }

    fn program(&self, command: &str) -> bool {
        if command.contains('/') {
            return runs(Path::new(command));
        }
        let dirs = self.path.iter().flat_map(std::env::split_paths);
        dirs.map(|d| d.join(command)).any(|f| runs(&f))
    }
}
