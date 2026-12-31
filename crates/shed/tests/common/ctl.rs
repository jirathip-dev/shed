use std::path::Path;

use crate::program::program;

pub const TOOLS: &str = "SHED_SERVICE_TOOLS";

/// What the fakes of an installed `shed` do after they log their call.
pub const SERVES: &str = "case \"$1 $CTL_STATE\" in 'print inactive') exit 3; esac\n\
    case \"$*\" in *\" show \"*) printf 'ActiveState=%s\\n\\n' \"${CTL_STATE:-active}\" \"${CTL_STATE:-active}\"; esac\n\
    case \"$1$CTL_PROGRAM\" in print/*) echo \"program = $CTL_PROGRAM\"; esac\n\
    case \"$*\" in *\" start \"*|kickstart*) \"$SHED_BIN\" serve </dev/null >/dev/null 2>&1 & esac\n";

pub fn text(then: &str) -> String {
    let log = "echo \"$(basename \"$0\") $*\" >> \"$(dirname \"$0\")/ctl.log\"";
    format!("#!/bin/sh\n{log}\n{then}")
}

pub fn fake(bin: &Path, then: &str) {
    std::fs::create_dir_all(bin).expect("fake bin");
    for ctl in ["launchctl", "systemctl"] {
        program(&bin.join(ctl), &text(then));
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
