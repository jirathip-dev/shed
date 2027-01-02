#[test]
fn ends() {}

#[test]
fn leads_no_session() {
    let asked = "import os, sys; binary = os.getppid(); sys.exit(os.getsid(binary) == binary)";
    assert!(std::process::Command::new("python3").args(["-c", asked]).status().unwrap().success());
}

#[test]
fn never_ends() {
    use std::os::unix::process::CommandExt as _;
    use std::process::Command;

    let own_session = r#"exec python3 -c 'import os; os.setsid(); os.execvp("sleep", ["sleep", "1020"])'"#;
    let mut parents = Vec::new();
    for (own_group, program) in [(false, "exec sleep 1020"), (true, "exec sleep 1020"), (false, own_session)] {
        let mut parent = Command::new("sh");
        parent.args(["-c", &format!("({program}) >/dev/null 2>&1 & echo $!")]);
        if own_group {
            parent.process_group(0);
        }
        parents.push(parent);
    }
    let unmarked = r#"import subprocess
start = '"$@" >/dev/null 2>&1 & echo $!'
subprocess.run(["sh", "-c", start, "sh", "env", "-i", "sleep", "1020"], start_new_session=True)"#;
    let mut parent = Command::new("python3");
    parent.args(["-c", unmarked]);
    parents.push(parent);
    let mut pids = format!("{}\n", std::process::id());
    for mut parent in parents {
        pids += &String::from_utf8(parent.output().unwrap().stdout).unwrap();
    }
    let mut child = Command::new("sleep").arg("1020").spawn().unwrap();
    pids += &format!("{}\n", child.id());
    std::fs::write(std::env::temp_dir().join("hang-pids"), pids).unwrap();
    child.wait().unwrap();
}
