use std::path::PathBuf;

use crate::runner;

pub(crate) fn temp_dir(name: &str) -> PathBuf {
    struct Made(std::cell::RefCell<Vec<PathBuf>>);
    impl Drop for Made {
        fn drop(&mut self) {
            for dir in self.0.borrow().iter() {
                std::fs::remove_dir_all(dir).ok();
            }
        }
    }
    thread_local!(static MADE: Made = const { Made(std::cell::RefCell::new(Vec::new())) });
    let dir = std::env::temp_dir().join(format!("shed-{name}-{}", runner::pid()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("temp dir");
    MADE.with(|m| m.0.borrow_mut().push(dir.clone()));
    dir
}
