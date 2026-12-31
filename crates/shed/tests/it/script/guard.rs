use std::time::Duration;

use serde_json::{Value, json};
use shed_host::Paths;

use super::{alive, code, error_code, guard, hook, lines, script, start, touch};
use crate::common::{Server, eventually, temp_dir};

#[test]
fn no_guard_refuses_what_acts_and_a_read_needs_no_guard() {
    let dir = temp_dir("script-noguard");
    let _server = Server::start(&dir);
    let marker = dir.join("marker");
    let reply = code(&dir, &touch(&marker));
    assert_eq!(error_code(&reply), "NO_GUARD", "{reply}");
    assert!(!marker.exists());
    assert_eq!(reply["acting"][0]["error"]["code"], "NO_GUARD");
    start(&dir, "t");
    eventually("the terminal's output", || {
        let read = crate::common::Shed::new(crate::SHED)
            .arg("--dir")
            .arg(&dir)
            .args(["read", "t"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&read.stdout).contains("line two")
    });
    let read = "const l = await shed.ls({}); const r = await shed.read({ name: l[0].name }); return r.text.includes('line two');";
    let mut reply = code(&dir, read);
    reply.as_object_mut().unwrap().remove("ms");
    assert_eq!(
        reply,
        json!({"result": true, "logs": [], "calls": 2, "acting": []})
    );
}

#[test]
fn each_guard_failure_refuses_per_run_and_per_call() {
    let dir = temp_dir("script-guards");
    let _server = Server::start(&dir);
    let marker = dir.join("marker");
    let cases = [
        ("deny", "run", "GUARD_REFUSED"),
        ("exit", "run", "GUARD_FAILED"),
        ("wrong-id", "run", "GUARD_FAILED"),
        ("hang", "run", "GUARD_TIMEOUT"),
        ("allow", "call", "GUARD_FAILED"),
    ];
    for (mode, per, want) in cases {
        guard(&dir, mode, per);
        let reply = code(&dir, &touch(&marker));
        assert_eq!(error_code(&reply), want, "{mode} per {per}: {reply}");
        assert_eq!(reply["error"]["name"], "GuardError");
        assert!(!marker.exists(), "{mode} per {per} ran the exec");
    }
    hook(&dir, "sleep 5");
    assert_eq!(error_code(&code(&dir, &touch(&marker))), "GUARD_TIMEOUT");
    hook(
        &dir,
        "cat >/dev/null; echo first >&2; echo no pushing here >&2; exit 3",
    );
    let reply = code(&dir, &touch(&marker));
    assert_eq!(error_code(&reply), "GUARD_REFUSED");
    assert_eq!(
        reply["error"]["message"],
        "exec refused by the guard: no pushing here"
    );
    let config = Paths::in_dir(&dir).config;
    std::fs::write(&config, "[script]\nguard = [\"/no/such/guard\"]\n").unwrap();
    assert_eq!(error_code(&code(&dir, &touch(&marker))), "GUARD_FAILED");
    assert!(!marker.exists());
    hook(&dir, "cat >/dev/null");
    assert_eq!(code(&dir, &touch(&marker))["result"], 1);
    assert!(marker.exists());
}

#[test]
fn one_guard_process_serves_a_run_and_ends_with_it() {
    let dir = temp_dir("script-one");
    let _server = Server::start(&dir);
    start(&dir, "t");
    guard(&dir, "allow", "run");
    let reads = "for (let i = 0; i < 5; i++) { await shed.get({ name: 't' }); } return 0;";
    assert_eq!(code(&dir, reads)["result"], 0);
    assert!(
        lines(&dir, "starts").is_empty(),
        "a run of reads started a guard"
    );
    let acts = "for (let i = 0; i < 50; i++) { await shed.state({ name: 't', state: 'working' }); } return 0;";
    let reply = code(&dir, acts);
    assert_eq!(reply["acting"].as_array().unwrap().len(), 50, "{reply}");
    let starts = lines(&dir, "starts");
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert_eq!(lines(&dir, "asked").len(), 50);
    eventually("the guard to end with its run", || !alive(&starts[0]));
}

#[test]
fn the_guard_gets_the_role_and_a_role_never_allows_more() {
    let dir = temp_dir("script-role");
    let _server = Server::start(&dir);
    start(&dir, "t");
    guard(&dir, "deny-rev", "run");
    let kill = "await shed.kill({ name: 't' }); return 'killed';";
    let caller = |role| json!({ "terminal": "impl-190", "role": role });
    let reply = script(&dir, &json!({ "code": kill, "caller": caller("rev") }));
    assert_eq!(error_code(&reply), "GUARD_REFUSED");
    assert_eq!(
        reply["error"]["message"],
        "kill refused by the guard: lanes are stopped with drover kill"
    );
    let asked: Value = serde_json::from_str(&lines(&dir, "asked")[0]).unwrap();
    assert_eq!(asked["caller"], caller("rev"));
    assert_eq!(asked["params"], json!({ "name": "t" }));
    std::fs::remove_file(Paths::in_dir(&dir).config).unwrap();
    let reply = script(
        &dir,
        &json!({ "code": kill, "caller": caller("orchestrator") }),
    );
    assert_eq!(error_code(&reply), "NO_GUARD");
}

#[test]
fn the_reply_lists_every_acting_call() {
    let dir = temp_dir("script-acting");
    let server = Server::start(&dir);
    guard(&dir, "allow", "run");
    let d = dir.to_str().unwrap();
    let start = format!(
        "const lane = await shed.run({{ name: 'impl-192', cwd: {d:?}, cmd: ['cat'] }});
         await shed.get({{ name: lane.name }});
         await shed.send({{ name: lane.name, text: 'hi' }});
         return lane.name;"
    );
    let reply = code(&dir, &start);
    assert_eq!(reply["result"], "impl-192", "{reply}");
    let acting = reply["acting"].as_array().unwrap();
    let methods: Vec<&str> = acting
        .iter()
        .map(|a| a["method"].as_str().unwrap())
        .collect();
    assert_eq!(methods, ["run", "send"]);
    assert_eq!(acting[0]["result"]["name"], "impl-192");
    assert_eq!(
        acting[1],
        json!({"method": "send", "params": {"name": "impl-192", "text": "hi"}, "result": {}})
    );
    assert_eq!(reply["calls"], 3);
    let late = format!(
        "console.log('before');
         await shed.exec({{ cmd: ['sh', '-c', 'touch up; exec sleep 30'], cwd: {d:?} }}); return 1;"
    );
    let reply = std::thread::scope(|s| {
        let reply = s.spawn(|| script(&dir, &json!({ "code": late, "timeout": 60 })));
        eventually("the exec runs", || dir.join("up").exists());
        server.1.jump(Duration::from_mins(1));
        reply.join().expect("a reply")
    });
    assert_eq!(error_code(&reply), "DEADLINE");
    assert_eq!(reply["logs"], json!(["before"]));
    assert_eq!(reply["acting"][0]["error"]["code"], "CANCELLED");
}

#[test]
fn acting_over_the_limit_keeps_each_method() {
    let dir = temp_dir("script-limit");
    let _server = Server::start(&dir);
    guard(&dir, "allow", "run");
    start(&dir, "t");
    let writes = "const note = 'x'.repeat(300000);
         for (let i = 0; i < 20; i++) { await shed.state({ name: 't', state: 'working', note }); }
         return 1;";
    let reply = code(&dir, writes);
    assert_eq!(error_code(&reply), "REPLY_LIMIT", "{}", reply["error"]);
    let acting = reply["acting"].as_array().unwrap();
    assert_eq!(acting.len(), 20);
    assert!(
        acting
            .iter()
            .all(|a| *a == json!({"method": "state", "result": true}))
    );
    let big = code(&dir, "return 'x'.repeat(9000000);");
    assert_eq!(error_code(&big), "REPLY_LIMIT");
    assert!(big.get("result").is_none());
}
