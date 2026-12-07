use shed_proto::Status;

use crate::record;

#[test]
fn claude_status_from_its_json() {
    let c = record("claude");
    let read = |ok, stdout: &str| c.read_status(ok, stdout, "");
    assert_eq!(
        read(
            true,
            r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "o@example.com"}"#
        ),
        status(
            true,
            "signed in · claude.ai (o@example.com)",
            Some("o@example.com")
        )
    );
    assert_eq!(
        read(true, r#"{"loggedIn": true, "orgName": "Acme"}"#),
        status(true, "signed in", Some("Acme"))
    );
    assert_eq!(
        read(false, r#"{"loggedIn": false, "authMethod": "none"}"#),
        status(false, "signed out", None)
    );
    assert_eq!(
        read(true, r#"{"a": 1}"#),
        status(true, "status unknown", None)
    );
    assert_eq!(
        read(true, "Logged in\n as owner"),
        status(true, "Logged in as owner", None)
    );
}

#[test]
fn a_record_without_status_read_is_its_exit_and_output() {
    let c = record("codex");
    assert_eq!(
        c.read_status(true, "  Logged in\n  as owner", ""),
        status(true, "Logged in as owner", None)
    );
    assert_eq!(
        c.read_status(false, "", "not signed in\n"),
        status(false, "not signed in", None)
    );
    assert_eq!(c.read_usage("Current session: 4% used", 0), None);
}

#[test]
fn codex_reads_its_status_without_a_status_read_table() {
    assert!(record("codex").status_read.is_none());
}

fn status(signed_in: bool, line: &str, who: Option<&str>) -> Status {
    Status {
        signed_in,
        line: line.to_owned(),
        who: who.map(str::to_owned),
    }
}
