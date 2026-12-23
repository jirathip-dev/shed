use std::path::{Path, PathBuf};

use serde_json::Value;
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{ErrorCode, Input, Method, SendParams, Upload, UploadParams, frame};

use super::{fake_agent, ok, sha256, until};
use crate::common::{Server, eventually, temp_dir};

const MB: usize = 1 << 20;

fn conn(dir: &Path) -> Conn {
    Conn::connect(&Paths::in_dir(dir).socket).expect("connect")
}

fn folder(dir: &Path, name: &str) -> PathBuf {
    let state = Paths::in_dir(dir).state;
    state
        .with_file_name("uploads")
        .join(format!("{name}.files"))
}

fn bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from((i * 7 + usize::from(seed)) % 256).expect("a byte"))
        .collect()
}

fn upload(dir: &Path, name: &str, file: &str, data: &[u8]) -> Result<Upload, shed_client::Error> {
    let mut client = conn(dir);
    let mut done = Upload::default();
    for (i, chunk) in data.chunks(MB / 3).enumerate() {
        let first = i == 0;
        done = client.call(
            Method::Upload,
            &UploadParams {
                name: name.to_owned(),
                file: first.then(|| file.to_owned()),
                handle: (!first).then(|| done.handle.clone()),
                offset: done.size,
                data: chunk.to_vec(),
            },
        )?;
    }
    Ok(done)
}

fn start(dir: &Path, name: &str, caps: &str) {
    let agent = fake_agent();
    let agent = agent.to_str().expect("utf-8");
    let run = [
        "run", "--name", name, "--acp", "fake", "--", "python3", agent,
    ];
    let caps: &[&str] = if caps.is_empty() {
        &[]
    } else {
        &["--prompt-caps", caps]
    };
    ok(dir, &[&run[..], caps].concat());
    let ready = [
        "wait",
        name,
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(dir, &ready);
}

fn send(
    dir: &Path,
    name: &str,
    text: String,
    attachments: Vec<String>,
) -> Result<(), shed_client::Error> {
    let params = SendParams {
        name: name.to_owned(),
        text,
        attachments,
        ..SendParams::default()
    };
    conn(dir).call::<_, Value>(Method::Send, &params).map(drop)
}

struct File {
    name: &'static str,
    data: Vec<u8>,
}

fn file(name: &'static str, data: Vec<u8>) -> File {
    File { name, data }
}

fn delivered(dir: &Path, name: &str, files: &[File]) -> Vec<String> {
    let handles: Vec<String> = (files.iter())
        .map(|f| upload(dir, name, f.name, &f.data).expect("upload").handle)
        .collect();
    let prompt = frame(&Input::Prompt("blocks".to_owned()));
    send(dir, name, prompt, handles).expect("send");
    until(dir, name, "done");
    let lines = files.len().to_string();
    let text = ok(dir, &["read", name, "--lines", &lines]);
    text.lines().map(str::to_owned).collect()
}

fn link(dir: &Path, name: &str, mime: &str, n: usize, file: &File) -> String {
    let path = folder(dir, name).join(format!("{n}-{}", file.name));
    assert_eq!(sha256(&path), sha256_of(dir, &file.data), "{}", file.name);
    format!(
        "resource_link {mime} file://{} {} {n}-{}",
        path.display(),
        file.data.len(),
        file.name
    )
}

fn sha256_of(dir: &Path, data: &[u8]) -> String {
    let path = dir.join("original");
    std::fs::write(&path, data).expect("write the original");
    sha256(&path)
}

#[test]
fn each_file_goes_as_the_block_its_type_size_and_the_agents_capabilities_allow() {
    let dir = temp_dir("acp-attach");
    let _server = Server::start(&dir);
    let files = [
        file("shot.png", bytes(MB + 5, 1)),
        file("edge.jpg", bytes(5 * MB, 2)),
        file("huge.png", bytes(5 * MB + 1, 3)),
        file("voice.mp3", bytes(1000, 4)),
        file("log.txt", b"line one\nline two\n".to_vec()),
        file("data.json", b"{\"a\": 1}".to_vec()),
        file("edge.csv", vec![b'x'; MB]),
        file("blob.bin", bytes(300, 5)),
    ];
    start(&dir, "all", "image,audio,embeddedContext");
    let got = delivered(&dir, "all", &files);
    let sha = |i: usize| sha256_of(&dir, &files[i].data);
    let uri = |n: &str| format!("file://{}", folder(&dir, "all").join(n).display());
    assert_eq!(
        got,
        [
            format!("image image/png {}", sha(0)),
            format!("image image/jpeg {}", sha(1)),
            link(&dir, "all", "image/png", 1, &files[2]),
            format!("audio audio/mpeg {}", sha(3)),
            format!(
                "resource text/plain {} 'line one\\nline two\\n'",
                uri("1-log.txt")
            ),
            format!(
                "resource application/json {} '{{\"a\": 1}}'",
                uri("1-data.json")
            ),
            link(&dir, "all", "text/csv", 1, &files[6]),
            link(&dir, "all", "None", 1, &files[7]),
        ]
    );
    let small = [&files[0], &files[3], &files[4], &files[7]].map(|f| file(f.name, f.data.clone()));
    start(&dir, "none", "");
    assert_eq!(
        delivered(&dir, "none", &small),
        [
            link(&dir, "none", "image/png", 1, &small[0]),
            link(&dir, "none", "audio/mpeg", 1, &small[1]),
            link(&dir, "none", "None", 1, &small[2]),
            link(&dir, "none", "None", 1, &small[3]),
        ]
    );
}

#[test]
fn a_pty_gets_the_paths_an_upload_over_the_cap_is_refused_and_rm_deletes_the_files() {
    let dir = temp_dir("pty-attach");
    let _server = Server::with_env(&dir, "3600", &[("SHED_UPLOAD_MAX", "1M")]);
    ok(
        &dir,
        &["run", "--name", "p", "--size", "20x600", "--", "cat"],
    );
    let fits = upload(&dir, "p", "notes v2.txt", &bytes(MB, 6)).expect("1M fits");
    assert_eq!(fits.handle, "1-notes_v2.txt");
    let again = upload(&dir, "p", "notes v2.txt", b"x").expect("a second upload");
    assert_eq!(again.handle, "2-notes_v2.txt");
    let saved = folder(&dir, "p").join(&fits.handle);
    assert_eq!(sha256(&saved), sha256_of(&dir, &bytes(MB, 6)));
    let over = upload(&dir, "p", "big.bin", &bytes(MB + 1, 7)).expect_err("over the cap");
    assert_eq!(over.code(), Some(ErrorCode::Limit), "{over}");
    assert!(!folder(&dir, "p").join("3-big.bin").exists());
    for handle in ["3-big.bin", "../p.files/1-notes_v2.txt", "nope"] {
        let refused = send(&dir, "p", "x".to_owned(), vec![handle.to_owned()]);
        let refused = refused.expect_err("not an upload of p");
        assert_eq!(refused.code(), Some(ErrorCode::InvalidParams), "{handle}");
    }
    send(
        &dir,
        "p",
        "look at".to_owned(),
        vec![fits.handle, again.handle],
    )
    .expect("send");
    let line = format!(
        "look at {} {}",
        saved.display(),
        folder(&dir, "p").join("2-notes_v2.txt").display()
    );
    eventually("the paths on the screen", || {
        ok(&dir, &["read", "p"])
            .lines()
            .any(|l| l.trim_end() == line)
    });
    ok(&dir, &["kill", "p"]);
    ok(&dir, &["rm", "p"]);
    assert!(!folder(&dir, "p").exists());
}
