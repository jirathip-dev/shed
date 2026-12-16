use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, to_value};
use shed_proto::{ExecParams, ExecResult, Sandbox};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(ExecParams {
            cmd: vec!["git".into(), "status".into(), "--short".into()],
            cwd: Some(PathBuf::from("/home/user/project")),
            timeout: Some(30.0),
            stdin: Vec::new(),
            env: BTreeMap::from([("GIT_PAGER".into(), "cat".into())]),
            machine: Some("box".into()),
            sandbox: Some(Sandbox {
                write: vec![PathBuf::from("/home/user/project")],
                hosts: vec!["github.com".into()],
                ..Sandbox::default()
            }),
            slot: None,
        })
        .unwrap(),
        to_value(ExecResult {
            code: 0,
            stdout: b" M src/lib.rs\n".to_vec(),
            stderr: Vec::new(),
        })
        .unwrap(),
    )
}
