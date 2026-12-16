use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::net::unix::OwnedWriteHalf;

use super::{Lines, call, registry, served};
use crate::Shared;
use crate::call::empty;
use crate::lock;
use crate::proto::{ErrorCode, Method};
use crate::registry::Registry;

async fn take(peer: &mut (Lines, OwnedWriteHalf), holder: &str, wait_s: u64) -> Value {
    let slot = serde_json::json!({"kind": "build", "holder": holder, "wait_s": wait_s});
    call(peer, Method::SlotTake, slot).await["result"].clone()
}

async fn holders(peer: &mut (Lines, OwnedWriteHalf)) -> Vec<(String, bool)> {
    let ls = call(peer, Method::SlotLs, empty()).await;
    let line = ls["result"]["line"].as_array().cloned().unwrap_or_default();
    let holder = |t: &Value| {
        (
            t["holder"].as_str().map(str::to_owned),
            t["running"].as_bool(),
        )
    };
    line.iter()
        .filter_map(|t| match holder(t) {
            (Some(h), Some(r)) => Some((h, r)),
            _ => None,
        })
        .collect()
}

async fn line_of_one(name: &str) -> (Shared, [(Lines, OwnedWriteHalf); 2]) {
    let reg = Arc::new(Mutex::new(registry(name)));
    let open = || async {
        let (_, lines, write) = served(Arc::clone(&reg), false).await;
        (lines, write)
    };
    let (mut a, b) = (open().await, open().await);
    let one = call(&mut a, Method::SlotLimits, serde_json::json!({"max": 1})).await;
    assert!(one["result"].is_object(), "{one}");
    (reg, [a, b])
}

#[tokio::test(start_paused = true)]
async fn a_waiter_past_its_wait_is_answered_not_admitted_and_leaves_the_line() {
    let (_reg, [mut a, mut b]) = line_of_one("slot-late").await;
    assert_eq!(take(&mut a, "a", 0).await["admitted"], true);
    let late = take(&mut b, "b", 5).await;
    assert_eq!(late, serde_json::json!({"admitted": false, "waited_s": 5}));
    assert_eq!(holders(&mut a).await, [("a".to_owned(), true)]);
}

#[tokio::test]
async fn a_closed_connection_frees_its_slot_for_the_next_waiter() {
    let (_reg, [mut a, mut b]) = line_of_one("slot-closed").await;
    assert_eq!(take(&mut a, "a", 0).await["admitted"], true);
    let waiter = tokio::spawn(async move { (take(&mut b, "b", 600).await, b) });
    while holders(&mut a).await.len() < 2 {
        tokio::task::yield_now().await;
    }
    drop(a);
    let (taken, mut b) = waiter.await.expect("the waiter");
    assert_eq!(taken["admitted"], true, "{taken}");
    assert_eq!(holders(&mut b).await, [("b".to_owned(), true)]);
    call(&mut b, Method::SlotFree, empty()).await;
    assert_eq!(holders(&mut b).await, []);
}

#[tokio::test]
async fn exec_with_a_slot_runs_only_once_admitted() {
    let (reg, [mut a, mut b]) = line_of_one("slot-exec").await;
    let dir = lock(&reg).path.with_file_name("ran");
    assert_eq!(take(&mut a, "a", 0).await["admitted"], true);
    let file = dir.clone();
    let exec = move |wait_s: u64| serde_json::json!({"cmd": ["touch", &file], "slot": {"kind": "build", "holder": "b", "wait_s": wait_s}});
    let late = call(&mut b, Method::Exec, exec(0)).await;
    assert_eq!(late["error"]["code"], ErrorCode::Io.code(), "{late}");
    assert!(!dir.exists(), "a late exec ran");
    let ran = tokio::spawn(async move { call(&mut b, Method::Exec, exec(600)).await });
    while holders(&mut a).await.len() < 2 {
        tokio::task::yield_now().await;
    }
    assert!(!dir.exists(), "exec ran before it was admitted");
    call(&mut a, Method::SlotFree, empty()).await;
    let ran = ran.await.expect("exec");
    assert_eq!(ran["result"]["code"], 0, "{ran}");
    assert!(dir.exists());
}

#[tokio::test]
async fn slot_limits_are_kept_in_slots_json_across_a_restart() {
    let reg = registry("slot-limits");
    let state = reg.path.clone();
    let (_, lines, write) = served(Arc::new(Mutex::new(reg)), false).await;
    let mut peer = (lines, write);
    let unset = call(&mut peer, Method::SlotLs, empty()).await;
    assert_eq!(
        unset["result"],
        serde_json::json!({"max": 3, "kinds": {}, "line": []})
    );
    let set = serde_json::json!({"max": 5, "kinds": {"build": 2}});
    call(&mut peer, Method::SlotLimits, set).await;
    let saved = std::fs::read_to_string(state.with_file_name("slots.json")).expect("slots.json");
    assert_eq!(saved, r#"{"max":5,"kinds":{"build":2}}"#);
    let again = Registry::load(&state, &state.with_file_name("shed.sock"), Vec::new());
    let (_, lines, write) = served(Arc::new(Mutex::new(again.expect("reloaded"))), false).await;
    let kept = call(&mut (lines, write), Method::SlotLs, empty()).await;
    assert_eq!(
        kept["result"],
        serde_json::json!({"max": 5, "kinds": {"build": 2}, "line": []})
    );
}
