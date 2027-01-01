use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

#[test]
fn every_generated_file_is_what_its_rows_say() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = shed_gen::files(&root).unwrap();
    if std::env::var_os("SHED_BLESS").is_some() {
        shed_gen::write(&root, &files).unwrap();
        return;
    }
    let strays = shed_gen::strays(&root, &files).unwrap();
    let have = |file: &str| fs::read_to_string(root.join(file)).unwrap_or_default();
    let stale = files.iter().filter(|(file, text)| have(file) != *text);
    let stale: Vec<&String> = stale.map(|(file, _)| file).chain(&strays).collect();
    assert!(stale.is_empty(), "run `just generate`: stale {stale:?}");
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

impl Scratch {
    fn new(name: &str, files: &[&str]) -> Self {
        let name = format!("{name}-{}", std::process::id());
        let root = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        for file in files {
            let path = root.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "old").unwrap();
        }
        root
    }

    fn link(&self, from: &str, to: &str) {
        let from = self.0.join(from);
        fs::create_dir_all(from.parent().unwrap()).unwrap();
        symlink(self.0.join(to), from).unwrap();
    }

    fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.0.join(file)).ok()
    }
}

#[test]
fn a_file_no_row_writes_is_a_stray_at_any_depth() {
    let files = [
        "crates/one/generated/kept.rs",
        "crates/one/generated/old/deep/er.txt",
        "crates/one/generated/old/table.rs",
        "crates/one/generated/tables/kept.rs",
        "crates/one/generated/tables/stale.rs",
        "crates/one/src/lib.rs",
        "crates/two/src/lib.rs",
    ];
    let root = Scratch::new("strays", &files);
    let kept = files.iter().filter(|file| file.ends_with("kept.rs"));
    let kept: Vec<(String, String)> = kept.map(|f| ((*f).to_owned(), String::new())).collect();
    assert_eq!(
        shed_gen::strays(&root.0, &kept).unwrap(),
        [
            "crates/one/generated/old/deep/er.txt",
            "crates/one/generated/old/table.rs",
            "crates/one/generated/tables/stale.rs",
        ]
    );
}

const OUTPUTS: [&str; 2] = [
    "crates/one/generated/first.rs",
    "crates/one/generated/tables/kept.rs",
];

fn outputs() -> Vec<(String, String)> {
    OUTPUTS.map(|f| (f.to_owned(), "new".to_owned())).to_vec()
}

#[test]
fn a_write_through_a_symlink_is_refused_before_any_file_is_touched() {
    for (at, (link, to)) in [
        ("crates/one", "away"),
        ("crates/one/generated", "away/generated"),
        ("crates/one/generated/tables", "away/generated/tables"),
        (OUTPUTS[1], "away/generated/tables/kept.rs"),
        (OUTPUTS[1], "away/generated/none.rs"),
        ("crates/two/generated", "away/generated"),
    ]
    .into_iter()
    .enumerate()
    {
        let away = [
            "away/generated/first.rs",
            "away/generated/tables/kept.rs",
            "away/generated/tables/other.rs",
        ];
        let root = Scratch::new(&format!("linked-{at}"), &away);
        fs::create_dir_all(root.0.join("crates")).unwrap();
        root.link(link, to);
        let stray = "crates/three/generated/stray.rs";
        fs::create_dir_all(root.0.join("crates/three/generated")).unwrap();
        fs::write(root.0.join(stray), "old").unwrap();
        let why = shed_gen::write(&root.0, &outputs()).unwrap_err();
        assert!(why.contains(&format!("{link} is a symlink")), "{why}");
        assert_eq!(shed_gen::strays(&root.0, &outputs()), Err(why));
        for file in away.iter().chain([&stray]) {
            assert_eq!(root.read(file).as_deref(), Some("old"), "{link}: {file}");
        }
        assert_eq!(root.read("away/generated/none.rs"), None, "{link}");
    }
}

#[test]
fn a_write_removes_a_stray_symlink_and_not_what_it_names() {
    let away = ["away/file.rs", "away/folder/file.rs"];
    let root = Scratch::new("unlinked", &[&away[..], &OUTPUTS[..1]].concat());
    root.link("crates/one/generated/file.rs", away[0]);
    root.link("crates/one/generated/folder", "away/folder");
    shed_gen::write(&root.0, &outputs()).unwrap();
    for file in away {
        assert_eq!(root.read(file).as_deref(), Some("old"), "{file}");
    }
    for file in OUTPUTS {
        assert_eq!(root.read(file).as_deref(), Some("new"), "{file}");
    }
    assert_eq!(
        shed_gen::strays(&root.0, &outputs()),
        Ok(Vec::<String>::new())
    );
    assert!(!root.0.join("crates/one/generated/folder").is_symlink());
}
