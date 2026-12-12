use shed_proto::SecretSet;

#[test]
fn a_set_s_debug_leaves_the_value_out() {
    let set = SecretSet {
        name: "BOAT_API_KEY".into(),
        scope: Some("drover/app".into()),
        value: "bk_0123456789abcdef".into(),
    };
    let shown = format!("{set:?}");
    assert!(
        shown.contains("BOAT_API_KEY") && !shown.contains("bk_0123"),
        "{shown}"
    );
}
