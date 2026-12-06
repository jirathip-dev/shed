use shed_catalog::Catalog;
use shed_proto::StaleLock;

#[test]
fn claudes_record_names_its_refresh_lock_and_the_60_s_window() {
    let catalog = Catalog::built_in();
    let claude = catalog.by_id("claude-acp").cloned().unwrap_or_default();
    let lock = StaleLock {
        file: ".oauth_refresh.lock".into(),
        secs: 60,
    };
    assert_eq!(claude.stale_lock, Some(lock));
}
