use std::path::Path;

use super::shed;
use crate::common::temp_dir;

#[test]
fn skill_writes_the_client_skill_and_its_examples_as_the_repo_has_them() {
    let dir = temp_dir("skill");
    let listed = shed(&["skill", "--to", dir.to_str().unwrap()]);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skill/shed-client");
    let names = [
        "SKILL.md",
        "examples/lane.rs",
        "examples/events.rs",
        "examples/catalog.rs",
        "examples/fake.rs",
    ];
    for name in names {
        let written = dir.join("shed-client").join(name);
        assert!(listed.contains(written.to_str().unwrap()), "{listed}");
        let want = std::fs::read_to_string(repo.join(name)).unwrap();
        assert_eq!(std::fs::read_to_string(&written).unwrap(), want, "{name}");
    }
    assert_eq!(listed.lines().count(), names.len());
    assert_eq!(shed(&["skill", "--to", dir.to_str().unwrap()]), listed);
}

fn skill_in(cwd: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(super::SHED)
        .current_dir(cwd)
        .arg("skill")
        .args(args)
        .output()
        .expect("shed runs")
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

fn put(folder: &Path, name: &str, description: &str) {
    std::fs::create_dir_all(folder.join(name)).unwrap();
    let file =
        format!("---\nname: {name}\ndescription: {description}\n---\nThe steps of {name}.\n");
    std::fs::write(folder.join(name).join("SKILL.md"), file).unwrap();
}

fn repo(label: &str) -> std::path::PathBuf {
    let root = temp_dir(label);
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src/api")).unwrap();
    let skills = root.join(".agents/skills");
    put(&skills, "release", &"r".repeat(276));
    put(&skills, "review", "Review a PR against the repo's rules.");
    let links = root.join(".claude/skills");
    std::fs::create_dir_all(&links).unwrap();
    for name in ["release", "review"] {
        std::os::unix::fs::symlink(format!("../../.agents/skills/{name}"), links.join(name))
            .unwrap();
    }
    root
}

#[test]
fn skill_ls_and_read_with_no_flag_read_the_repos_agents_skills_from_a_subfolder() {
    let root = repo("skill-repo");
    let out = skill_in(&root.join("src/api"), &["ls"]);
    assert!(out.status.success(), "{out:?}");
    let want = format!(
        "NAME     DESCRIPTION\nrelease  {}\nreview   Review a PR against the repo's rules.\n",
        "r".repeat(276)
    );
    assert_eq!(text(&out.stdout), want);
    assert_eq!(text(&out.stderr), "");
    let out = skill_in(&root.join("src/api"), &["read", "review"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(text(&out.stdout), "The steps of review.\n");
}

#[test]
fn skill_ls_and_read_from_linked_claude_skills_print_the_same_bytes() {
    let root = repo("skill-links");
    for args in [&["ls"][..], &["read", "release"]] {
        let plain = skill_in(&root, args);
        let linked = skill_in(&root, &[args, &["--from", ".claude/skills"]].concat());
        assert!(
            plain.status.success() && linked.status.success(),
            "{linked:?}"
        );
        assert_eq!(linked.stdout, plain.stdout, "{args:?}");
    }
}

#[test]
fn skill_ls_and_read_print_json() {
    let root = repo("skill-json");
    let out = std::process::Command::new(super::SHED)
        .current_dir(&root)
        .args(["--json", "skill", "ls"])
        .output()
        .unwrap();
    let ls: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        ls["skills"][1],
        serde_json::json!({"name": "review", "description": "Review a PR against the repo's rules."})
    );
    assert_eq!(ls["refused"], serde_json::json!([]));
    let out = std::process::Command::new(super::SHED)
        .current_dir(&root)
        .args(["--json", "skill", "read", "review"])
        .output()
        .unwrap();
    let read: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        read,
        serde_json::json!({"name": "review", "description": "Review a PR against the repo's rules.", "body": "The steps of review."})
    );
}

#[test]
fn skill_read_of_an_unknown_name_exits_1_naming_the_folder() {
    let root = repo("skill-unknown");
    let out = skill_in(&root, &["read", "relase"]);
    assert_eq!(out.status.code(), Some(1));
    let folder = root.join(".agents/skills");
    assert_eq!(
        text(&out.stderr),
        format!("shed: no skill relase in {}\n", folder.display())
    );
}

#[test]
fn skill_ls_lists_the_valid_skills_and_exits_1_with_a_line_per_broken_file() {
    let root = repo("skill-broken");
    put(&root.join(".agents/skills"), "old", &"o".repeat(1025));
    for args in [&["ls"][..], &["ls", "--from", ".agents/skills"]] {
        let out = skill_in(&root, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert_eq!(text(&out.stdout).lines().count(), 3, "{args:?}");
    }
    let out = skill_in(&root, &["ls"]);
    let file = root.join(".agents/skills/old/SKILL.md");
    assert_eq!(
        text(&out.stderr),
        format!(
            "shed: {}: description is 1025 characters, at most 1024\n",
            file.display()
        )
    );
    let out = skill_in(&root, &["read", "old"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("at most 1024"), "{out:?}");
}

#[test]
fn skill_with_no_flag_outside_a_repo_exits_1_naming_from() {
    let out = skill_in(Path::new("/"), &["ls"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "shed: / is in no git repository: name the skill folder with --from\n"
    );
}

#[test]
fn bare_skill_is_a_usage_error_and_to_does_not_combine_with_ls() {
    let dir = temp_dir("skill-bare");
    assert_eq!(skill_in(&dir, &[]).status.code(), Some(2));
    let d = dir.to_str().unwrap();
    assert_eq!(skill_in(&dir, &["--to", d, "ls"]).status.code(), Some(2));
}

#[test]
fn skill_to_then_ls_from_that_folder_lists_shed_client_with_nothing_refused() {
    let dir = temp_dir("skill-to-ls");
    shed(&["skill", "--to", dir.to_str().unwrap()]);
    let out = skill_in(&dir, &["ls", "--from", dir.to_str().unwrap()]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(text(&out.stderr), "");
    let listed = text(&out.stdout);
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(
        listed
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("shed-client  Talk to a shed server"),
        "{listed}"
    );
}
