use std::path::Path;

use crate::program::program;

pub const TOOLS: &str = "SHED_SERVICE_TOOLS";

pub fn fake(bin: &Path, then: &str) {
    std::fs::create_dir_all(bin).expect("fake bin");
    for ctl in ["launchctl", "systemctl"] {
        let log = "echo \"$(basename \"$0\") $*\" >> \"$(dirname \"$0\")/ctl.log\"";
        program(&bin.join(ctl), &format!("#!/bin/sh\n{log}\n{then}"));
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
