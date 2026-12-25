use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde_json::{Value, json};
use shed_client::{Calls as _, Conn, Shed};
use shed_host::proto::{Method, flow::Link};

use super::{eventually, fake_hosts, net, server};
use crate::common::temp_dir;

fn add(shed: &Path, config: &Path) -> Result<Value, shed_client::Error> {
    let params = json!({"name": "box", "target": "user@box.example", "ssh_config": config});
    Conn::connect(shed)?.call(Method::MachineAdd, &params)
}

#[test]
fn a_machine_is_linked_with_its_own_ssh_config_which_only_its_user_may_change() {
    let root = temp_dir("own-config");
    fake_hosts(&root);
    let _remote = server(&root, "remote");
    let local = server(&root, "local");
    let paths = shed_host::Paths::in_dir(&root.join("local"));
    let shed = Shed::at(&paths.socket);
    let config = root.join("ssh config");
    std::fs::write(&config, "Host *\n").expect("config");
    let mode = |mode| std::fs::set_permissions(&config, std::fs::Permissions::from_mode(mode));

    mode(0o620).expect("chmod");
    let refused = add(&paths.socket, &config).expect_err("others may write to it");
    assert!(refused.to_string().contains("no one else may write"));
    add(&paths.socket, Path::new("ssh config")).expect_err("a relative path");
    add(&paths.socket, &root.join("none")).expect_err("no such file");
    assert!(shed.machines().expect("machine.ls").is_empty());

    mode(0o600).expect("chmod");
    add(&paths.socket, &config).expect("add");
    let row = || shed.machines().expect("machine.ls").remove(0);
    let up = || row().link.is_some_and(|l| l.flow.state == Link::Up);
    eventually(&root, "the link to box", up);
    assert_eq!(row().ssh_config.as_deref(), Some(config.as_path()));
    let picks = format!("-F {} -o BatchMode=yes", config.display());
    let log = net(&root).1.log();
    assert!(!log.is_empty() && log.iter().all(|l| l.starts_with(&picks)));
    let saved = std::fs::read_to_string(&paths.config).expect("the config file");
    let line = format!(
        "box = {{ target = \"user@box.example\", ssh_config = \"{}\" }}\n",
        config.display()
    );
    assert!(saved.contains(&line), "{saved}");

    drop(local);
    let _local = server(&root, "local");
    eventually(&root, "the link after a restart", up);
    assert_eq!(row().ssh_config.as_deref(), Some(config.as_path()));

    shed.machine_add("box", "user@box.example").expect("add");
    assert_eq!(row().ssh_config, None, "the user's own again");
}
