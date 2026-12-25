use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

pub const TOOLS: &str = "SHED_SERVICE_TOOLS";

pub fn fake(bin: &Path, then: &str) {
    std::fs::create_dir_all(bin).expect("fake bin");
    for ctl in ["launchctl", "systemctl"] {
        let file = bin.join(ctl);
        let log = "echo \"$(basename \"$0\") $*\" >> \"$(dirname \"$0\")/ctl.log\"";
        std::fs::write(&file, format!("#!/bin/sh\n{log}\n{then}")).expect("fake ctl");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
}

pub fn log(bin: &Path) -> String {
    std::fs::read_to_string(bin.join("ctl.log")).unwrap_or_default()
}

pub fn before_path(bins: &[&Path]) -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    let bins: Vec<String> = bins.iter().map(|b| b.display().to_string()).collect();
    format!("{}:{path}", bins.join(":"))
}
