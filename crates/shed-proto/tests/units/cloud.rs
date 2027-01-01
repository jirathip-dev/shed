use serde_json::{from_value, json, to_value};
use shed_proto::{CloudBranch, CloudEnded, CloudInfo, CloudPlace};

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct CloudInfoBeforeEnded {
    place: CloudPlace,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_id: Option<String>,
}

#[test]
fn a_client_older_than_ended_still_reads_an_ended_cloud_lane() {
    let ended = CloudEnded {
        machine: "vm".to_owned(),
        deleted: true,
        commit: Some("abc".to_owned()),
        branch: Some(CloudBranch::Lacks),
        kept: Some("refs/shed-cloud/abc".to_owned()),
        unsaved_lost: Some(false),
    };
    let now = CloudInfo {
        place: CloudPlace::Cloud,
        name: "vm".to_owned(),
        provider: Some("boat".to_owned()),
        workspace: None,
        key_id: Some("k".to_owned()),
        ended: Some(ended),
    };
    let wire = to_value(&now).unwrap();
    let old: CloudInfoBeforeEnded = from_value(wire.clone()).unwrap();
    let was = CloudInfoBeforeEnded {
        place: CloudPlace::Cloud,
        name: "vm".to_owned(),
        key_id: Some("k".to_owned()),
    };
    assert_eq!(old, was);
    assert_eq!(from_value::<CloudInfo>(wire).unwrap(), now);
    let from_old: CloudInfo = from_value(to_value(was).unwrap()).unwrap();
    assert_eq!(from_old.ended, None);
}

#[test]
fn what_shed_could_not_tell_is_absent_and_never_false() {
    let unknown = CloudEnded {
        machine: "vm".to_owned(),
        ..CloudEnded::default()
    };
    let wire = json!({"machine": "vm", "deleted": false});
    assert_eq!(to_value(unknown).unwrap(), wire);
}
