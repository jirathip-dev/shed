use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use shed_host::host::Host;
use shed_host::runner::{Run, stand_in_for};

use super::{appended, says, var};

fn starts_none(args: &[String]) -> bool {
    !args.iter().any(|a| a == "start" || a == "kickstart")
}

/// Makes `host` run the ones its test wrote; the calls that start a server start the real ones.
pub fn stand_in(host: &Host) {
    let tools = host.vars().get(OsStr::new(crate::ctl::TOOLS));
    let Some(folder) = tools.map(PathBuf::from) else {
        return;
    };
    for name in ["launchctl", "systemctl"] {
        let path = folder.join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let serves = text.ends_with(crate::ctl::SERVES);
        if !serves && text != crate::ctl::text("") {
            continue;
        }
        let log = folder.join("ctl.log");
        let runs = move |run: Run| {
            appended(&log, &format!("{name} {}", run.args.join(" ")));
            if serves { served(&run) } else { 0 }
        };
        stand_in_for(path.to_str().expect("utf-8"), starts_none, Arc::new(runs));
    }
}

fn served(run: &Run) -> i32 {
    let [state, program] = ["CTL_STATE", "CTL_PROGRAM"].map(|v| var(v).unwrap_or_default());
    let prints = run.args.first().is_some_and(|a| a == "print");
    if prints && state == "inactive" {
        return 3;
    }
    if run.args.join(" ").contains(" show ") {
        let state = if state.is_empty() { "active" } else { &state };
        says(&run.line, &format!("ActiveState={state}\n\n").repeat(2));
    }
    if prints && program.starts_with('/') {
        says(&run.line, &format!("program = {program}\n"));
    }
    0
}
