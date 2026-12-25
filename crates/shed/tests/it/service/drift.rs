use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use serde_json::Value;
use shed_client::{Calls as _, Conn};
use shed_host::Paths;
use shed_host::proto::{Account, AccountLogin, AccountName, Login, Method};

use super::{command, shed, text};
use crate::common::{Server, eventually, temp_dir};

const SAME: &str = "cred-same-5f1e";
const OTHER: &str = "cred-other-9c3a";
const NEW: &str = "cred-new-71d4";
const DRIFT: &str = "keychain and .credentials.json disagree: run";
const DESKTOP: &str = "in a Terminal on this Mac's desktop session";

fn login_line(home: &Path) -> String {
    format!("sh {}/login", home.display())
}

fn fix(home: &Path, folder: Option<&Path>) -> String {
    let login = login_line(home);
    match folder {
        Some(f) => format!("{DRIFT} FAKE_HOME='{}' {login} {DESKTOP}", f.display()),
        None => format!("{DRIFT} {login} {DESKTOP}"),
    }
}

fn record(home: &Path) -> String {
    let security = home.join("security");
    format!(
        "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\nstatus = \"echo in\"\n\
         login = \"{}\"\n[credentials]\nfile = \".credentials.json\"\ndefault_dir = \".fake\"\n\
         service = \"Fake-credentials\"\nfolder_hash = 8\nkeychain = [\"{}\", \"{{service}}\"]\nmissing = 44\n",
        login_line(home),
        security.display()
    )
}

fn login_script(home: &Path) {
    let script = format!(
        "#!/bin/sh\nprintf '{NEW}' > '{h}/.fake/.credentials.json'\n\
         test -f '{h}/both' && printf '{NEW}' > '{h}/items/Fake-credentials'\nexit 0\n",
        h = home.display()
    );
    std::fs::write(home.join("login"), script).expect("fake login");
}

fn security(home: &Path) {
    let script = format!(
        "#!/bin/sh\necho \"$1\" >> '{h}/asked'\ntest -f '{h}/locked' && exit 36\n\
         test -f '{h}/items/'\"$1\" || exit 44\ncat '{h}/items/'\"$1\"\n",
        h = home.display()
    );
    let file = home.join("security");
    std::fs::write(&file, script).expect("fake security");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    std::fs::create_dir_all(home.join("items")).expect("items");
}

fn status(home: &Path, name: &str, seen: &mut String) -> Value {
    let d = home.to_str().expect("utf-8");
    let out = shed(
        home,
        &["--dir", d, "--json", "account", "status", "fake", name],
    );
    assert!(out.status.success(), "{out:?}");
    let out = text(&out);
    seen.push_str(&out);
    serde_json::from_str(&out).expect("JSON")
}

fn files(dir: &Path, skip: &[&Path], all: &mut String) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if skip.contains(&path.as_path()) {
            continue;
        }
        if path.is_dir() && !path.is_symlink() {
            files(&path, skip, all);
        } else if let Ok(bytes) = std::fs::read(&path) {
            all.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
}

#[test]
fn drift_between_the_keychain_and_the_credentials_file_marks_the_account() {
    let home = temp_dir("drift");
    let h = home.to_str().expect("utf-8");
    security(&home);
    std::fs::create_dir_all(home.join("providers")).expect("providers");
    std::fs::write(home.join("providers/fake.toml"), record(&home)).expect("record");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    let (cred, item) = (
        home.join(".fake/.credentials.json"),
        home.join("items/Fake-credentials"),
    );
    std::fs::create_dir_all(home.join(".fake")).expect("default folder");
    let mut seen = String::new();

    std::fs::write(&cred, SAME).expect("file");
    std::fs::write(&item, format!("{SAME}\n")).expect("item");
    let same = status(&home, "default", &mut seen);
    assert_eq!(
        (&same["flow"]["state"], &same["drift"]),
        (&"signed_in".into(), &"clear".into()),
        "{same}"
    );

    std::fs::write(&item, OTHER).expect("item");
    let drifted = status(&home, "default", &mut seen);
    assert_eq!(drifted["drift"], "drifted", "{drifted}");
    assert_eq!(drifted["line"], fix(&home, None));
    let d = home.to_str().expect("utf-8");
    let ls = text(&shed(&home, &["--dir", d, "account", "ls"]));
    assert!(ls.contains("fake/default  drifted  "), "{ls}");
    let doctor = text(&shed(&home, &["--dir", d, "doctor"]));
    let row = format!("account  fake/default drifted: {}\n", fix(&home, None));
    assert!(doctor.contains(&row), "{doctor}");
    seen.push_str(&ls);
    seen.push_str(&doctor);
    seen.push_str(&text(&shed(
        &home,
        &["--dir", d, "--json", "account", "ls"],
    )));

    std::fs::remove_file(&cred).expect("rm file");
    let missing = status(&home, "default", &mut seen);
    assert_eq!(
        (&missing["flow"]["state"], &missing["drift"]),
        (&"signed_in".into(), &"clear".into())
    );

    std::fs::write(&cred, SAME).expect("file");
    std::fs::write(home.join("locked"), "").expect("lock");
    let unknown = status(&home, "default", &mut seen);
    assert_eq!(unknown["drift"], "unknown", "{unknown}");
    assert_eq!(unknown["line"], "keychain not readable: drift unknown");
    std::fs::remove_file(home.join("locked")).expect("unlock");

    let out = shed(&home, &["--dir", d, "account", "add", "fake", "work"]);
    assert!(out.status.success(), "{out:?}");
    let folder = home.join("accounts/fake/work");
    std::fs::write(folder.join(".credentials.json"), SAME).expect("file");
    status(&home, "work", &mut seen);
    let asked = std::fs::read_to_string(home.join("asked")).expect("asked");
    let service = asked.lines().last().expect("a service").to_owned();
    let hash = service.strip_prefix("Fake-credentials-").expect("suffixed");
    assert!(
        hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "{service}"
    );
    std::fs::write(home.join("items").join(&service), OTHER).expect("item");
    let work = status(&home, "work", &mut seen);
    assert_eq!(work["line"], fix(&home, Some(&folder)), "{work}");

    let inputs = [
        cred.as_path(),
        &home.join("items"),
        &folder.join(".credentials.json"),
    ];
    files(&home, &inputs, &mut seen);
    for secret in [SAME, OTHER] {
        assert!(!seen.contains(secret), "{secret} leaked");
    }
}

fn two_copies(home: &Path) -> (PathBuf, PathBuf) {
    let (cred, item) = (
        home.join(".fake/.credentials.json"),
        home.join("items/Fake-credentials"),
    );
    std::fs::create_dir_all(home.join(".fake")).expect("default folder");
    std::fs::write(&cred, SAME).expect("file");
    std::fs::write(&item, OTHER).expect("item");
    (cred, item)
}

#[test]
fn a_login_that_leaves_the_keychain_behind_fails_with_its_cause() {
    let home = temp_dir("drift-login");
    let (h, d) = (home.to_str().expect("utf-8"), home.to_str().expect("utf-8"));
    security(&home);
    login_script(&home);
    std::fs::create_dir_all(home.join("providers")).expect("providers");
    std::fs::write(home.join("providers/fake.toml"), record(&home)).expect("record");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    let (cred, _) = two_copies(&home);
    let mut seen = String::new();

    let out = shed(&home, &["--dir", d, "account", "login", "fake", "default"]);
    let said = format!("{}{}", text(&out), String::from_utf8_lossy(&out.stderr));
    seen.push_str(&said);
    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains("login wrote .credentials.json but the keychain item still differs"),
        "{said}"
    );
    assert!(said.contains(&fix(&home, None)), "{said}");
    assert_eq!(std::fs::read_to_string(&cred).expect("file"), NEW);
    let drifted = status(&home, "default", &mut seen);
    assert_eq!(drifted["drift"], "drifted", "{drifted}");
    assert_eq!(drifted["line"], fix(&home, None), "{drifted}");
    assert!(
        !drifted["line"]
            .as_str()
            .unwrap_or_default()
            .contains("shed account login"),
        "{drifted}"
    );

    std::fs::write(home.join("both"), "").expect("both");
    let out = shed(
        &home,
        &["--dir", d, "--json", "account", "login", "fake", "default"],
    );
    let said = format!("{}{}", text(&out), String::from_utf8_lossy(&out.stderr));
    seen.push_str(&said);
    assert!(out.status.success(), "{said}");
    let ready = status(&home, "default", &mut seen);
    assert_eq!(
        (&ready["flow"]["state"], &ready["drift"]),
        (&"signed_in".into(), &"clear".into()),
        "{ready}"
    );

    files(
        &home,
        &[cred.as_path(), &home.join("items"), &home.join("login")],
        &mut seen,
    );
    for secret in [SAME, OTHER, NEW] {
        assert!(!seen.contains(secret), "{secret} leaked");
    }
}

fn usage_of(home: &Path) -> String {
    format!(
        "\n[usage]\ncommand = \"cat '{}/items/Fake-credentials' >/dev/null && echo Session: 40% used\"\n\
         fresh = 300\nhold = 3600\n[[usage.windows]]\nid = \"5h\"\nline = \"Session:\"\n\
         used = \"% used\"\nresets = \"resets \"\n",
        home.display()
    )
}

#[test]
fn with_a_usage_reading_an_old_file_is_a_note_and_a_login_that_wrote_only_the_file_still_fails() {
    let home = temp_dir("drift-usage");
    let (h, d) = (home.to_str().expect("utf-8"), home.to_str().expect("utf-8"));
    security(&home);
    login_script(&home);
    std::fs::create_dir_all(home.join("providers")).expect("providers");
    let with_usage = format!("{}{}", record(&home), usage_of(&home));
    std::fs::write(home.join("providers/fake.toml"), with_usage).expect("record");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    let (cred, item) = two_copies(&home);
    let mut seen = String::new();
    let mut says = |args: &[&str]| {
        let out = shed(&home, &[&["--dir", d], args].concat());
        let said = format!("{}{}", text(&out), String::from_utf8_lossy(&out.stderr));
        seen.push_str(&said);
        (out.status.success(), said)
    };
    let note = "in · .credentials.json holds another login; the one in use works";

    let (_, read) = says(&["account", "status", "fake", "default"]);
    assert!(read.contains("fake/default  signed_in  "), "{read}");
    assert!(
        read.trim_end()
            .ends_with(&format!(" ago  -  5h 40%  -  {note}")),
        "{read}"
    );
    let (_, doctor) = says(&["doctor"]);
    assert!(!doctor.contains("fake/default drifted"), "{doctor}");

    says(&["account", "set", "fake", "default", "--ends", "2020-01-01"]);
    let (ok, said) = says(&["account", "login", "fake", "default"]);
    assert!(!ok, "{said}");
    assert!(
        said.contains("login wrote .credentials.json but the keychain item still differs"),
        "{said}"
    );
    assert!(said.contains(&fix(&home, None)), "{said}");
    assert_eq!(std::fs::read_to_string(&cred).expect("file"), NEW);
    let (_, ls) = says(&["account", "ls"]);
    assert!(
        ls.contains("fake/default  signed_in (ended 2020-01-01)  "),
        "{ls}"
    );

    let script = format!("#!/bin/sh\nprintf '{SAME}' > '{}'\n", item.display());
    std::fs::write(home.join("login"), script).expect("a login to the keychain only");
    let (ok, said) = says(&["account", "login", "fake", "default"]);
    assert!(ok, "{said}");
    assert!(said.contains("fake/default  signed_in"), "{said}");
    assert!(said.contains(note), "{said}");

    says(&["--json", "account", "ls"]);
    files(
        &home,
        &[cred.as_path(), &home.join("items"), &home.join("login")],
        &mut seen,
    );
    for secret in [SAME, OTHER, NEW] {
        assert!(!seen.contains(secret), "{secret} leaked");
    }
}

#[test]
fn a_caller_that_joins_a_login_after_it_wrote_the_file_is_told_the_same_failure() {
    let home = temp_dir("drift-join");
    let (h, d) = (home.to_str().expect("utf-8"), home.to_str().expect("utf-8"));
    security(&home);
    let script = format!(
        "#!/bin/sh\nprintf '{NEW}' > '{h}/.fake/.credentials.json'\n\
         until test -f '{h}/go'; do sleep 0.1; done\n"
    );
    std::fs::write(home.join("login"), script).expect("a login that waits");
    std::fs::create_dir_all(home.join("providers")).expect("providers");
    let with_usage = format!("{}{}", record(&home), usage_of(&home));
    std::fs::write(home.join("providers/fake.toml"), with_usage).expect("record");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    let (cred, _) = two_copies(&home);
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let file = std::fs::File::options().write(true).open(&cred);
    file.expect("open").set_modified(old).expect("mtime");

    let login = ["--dir", d, "account", "login", "fake", "default"];
    let first = command(&home, &login, &[]).started();
    eventually("the login's file", || {
        std::fs::read_to_string(&cred).is_ok_and(|held| held == NEW)
    });
    let conn = || Conn::connect(&Paths::in_dir(&home).socket).expect("connect");
    let params = AccountLogin {
        provider: "fake".into(),
        name: "default".into(),
        ..AccountLogin::default()
    };
    let joined: Login = conn().account_login(&params).expect("joined");
    assert_eq!(joined.terminal, "login-fake-default");
    assert_eq!(joined.file_at, Some(1_700_000_000_000));

    std::fs::write(home.join("go"), "").expect("go");
    let first = first.recv().expect("the first caller");
    assert!(!first.status.success(), "{first:?}");
    let why = "login wrote .credentials.json but the keychain item still differs";
    assert!(text(&first).contains(why), "{first:?}");
    let status = AccountName {
        provider: params.provider,
        name: params.name,
        file_at: joined.file_at,
        machine: None,
    };
    let read: Result<Account, _> = conn().call(Method::AccountStatus, &status);
    let refused = read.expect_err("the joined caller is refused").to_string();
    assert!(refused.contains(why), "{refused}");
}
