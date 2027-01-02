use super::*;

#[tokio::test(start_paused = true)]
async fn a_call_and_its_repeats_are_no_success_until_the_change_is_saved() {
    let reg = registry("unsaved");
    let path = reg.path.clone();
    let block = path.with_extension("json.tmp");
    let shared = Arc::new(Mutex::new(reg));
    tokio::spawn(registry::keep_saved(Arc::clone(&shared)));
    let (_, lines, write) = served(Arc::clone(&shared), false).await;
    let mut peer = (lines, write);
    let run = |name: &str| serde_json::json!({"name": name, "id": format!("{name}-1"), "cwd": "/", "cmd": ["true"]});
    let rm = serde_json::json!({"name": "saved"});
    let crashed = || {
        let left = temp_dir("unsaved-crashed").join("state.json");
        std::fs::copy(&path, &left).expect("what the crash leaves");
        let next = Registry::load(&left, Path::new("shed.sock"), Vec::new()).expect("a restart");
        let all = next.ls(&proto::LsParams::default()).into_iter();
        all.map(|t| t.id).collect::<Vec<_>>()
    };
    let ok = call(&mut peer, Method::Run, run("saved")).await;
    assert!(ok["result"].is_object(), "{ok}");
    assert!(std::fs::read_to_string(&path).is_ok_and(|f| f.contains("saved-1")));
    let wait = serde_json::json!({"name": "saved", "until": ["done"], "timeout": 10});
    let lost = clock::now() + clock::PATIENCE;
    let ended = loop {
        let told = call(&mut peer, Method::Wait, wait.clone()).await;
        if told["result"]["outcome"] != "timeout" {
            break told;
        }
        assert!(clock::now() < lost, "the program never ends");
    };
    assert_eq!(ended["result"]["outcome"], "exited", "{ended}");

    while std::fs::create_dir(&block).is_err() {
        clock::rest(Duration::from_millis(10)).await;
    }
    let file = std::fs::read(&path).expect("the state file");
    for method in [
        Method::Run,
        Method::Rm,
        Method::Run,
        Method::Rm,
        Method::Kill,
    ] {
        let params = if method == Method::Run {
            run("lost")
        } else {
            rm.clone()
        };
        let told = call(&mut peer, method, params).await;
        assert_eq!(told["error"]["code"], -32026, "{told}");
        let why = told["error"]["message"].as_str().unwrap_or_default();
        assert!(
            why.contains("not saved") && told["result"].is_null(),
            "{told}"
        );
    }
    for method in [Method::Rm, Method::Kill] {
        let missing = serde_json::json!({"name": "never"});
        let told = call(&mut peer, method, missing).await;
        assert_eq!(told["error"]["code"], -32002, "{told}");
    }
    let now = std::fs::read(&path).expect("the state file");
    assert!(now == file, "a crash now undoes both");

    std::fs::remove_dir(&block).expect("free");
    let ok = call(&mut peer, Method::Run, run("lost")).await;
    assert_eq!(ok["result"]["id"], "lost-1", "{ok}");
    assert_eq!(crashed(), ["lost-1"], "a crash now undoes neither");
    let gone = call(&mut peer, Method::Rm, rm).await;
    assert_eq!(gone["error"]["code"], -32002, "{gone}");
    let ok = call(&mut peer, Method::Run, run("next")).await;
    assert!(ok["result"].is_object(), "{ok}");
    let again = async { lock(&shared).repeated("next") };
    let ((), owed) = registry::answering(again).await;
    assert_eq!(owed, 0, "a repeat of a saved call waits for no write");
    assert_eq!(crashed(), ["lost-1", "next-1"]);
}
