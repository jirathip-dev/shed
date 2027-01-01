use shed_core::{Terminal, clock};

use crate::terminal::{SIZE, eventually, sh};

#[tokio::test]
async fn bug_881_the_last_output_and_the_exit_between_two_looks_still_match() {
    let t = sh("read word; echo \"got $word\"", SIZE);
    let mut looks = 0;
    let done = |t: &Terminal| {
        let shown = t.screen().contains("got it");
        looks += 1;
        if looks == 1 {
            t.write(b"it\n").expect("write");
            eventually("the output and the exit", || {
                t.screen().contains("got it") && t.try_wait().expect("try_wait").is_some()
            });
        }
        shown
    };
    let deadline = Some(clock::now() + clock::PATIENCE);
    let woke = t.wait_until(done, deadline).await;
    assert!(matches!(woke, Ok(shed_core::Wake::Matched)), "{woke:?}");
}
