use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::common::{Temp, chars, put, text};
use shed_skills::{Entry, Error, Flaw, Folder, Limit, Listing, Name, REPO, Refused, Skill};

fn name(s: &str) -> Name {
    s.parse().unwrap()
}

fn entry(n: &str, description: &str) -> Entry {
    Entry {
        name: name(n),
        description: description.to_owned(),
    }
}

fn refused(path: PathBuf, why: Flaw) -> Refused {
    Refused { path, why }
}

#[test]
fn a_file_cooee_wrote_parses_and_is_written_back_byte_for_byte() {
    let file = "---\nname: bills\ndescription: Keep track of subscriptions and bills: what renews when, what it costs a year, what to cancel.\n---\n1. Collect each bill.\n2. Sort by date.\n";
    let skill = Skill::parse(name("bills"), file, Limit::Short).unwrap();
    assert_eq!(skill.body(), "1. Collect each bill.\n2. Sort by date.");
    assert_eq!(skill.file(), file);
}

#[test]
fn list_lists_valid_skills_skips_non_skills_and_refuses_each_broken_file_with_why() {
    let t = Temp::new("table");
    let dir = t.path().join("skills");
    let elsewhere = t.path().join("elsewhere");
    put(&dir, "good", &text("good", "Use it."));
    fs::write(dir.join("notes.txt"), "not a skill").unwrap();
    fs::create_dir_all(dir.join("empty")).unwrap();
    symlink(t.path().join("missing"), dir.join("gone")).unwrap();
    put(&elsewhere, "linked", &text("linked", "Linked file."));
    fs::create_dir_all(dir.join("linked")).unwrap();
    symlink(
        elsewhere.join("linked/SKILL.md"),
        dir.join("linked/SKILL.md"),
    )
    .unwrap();
    put(&dir, "Bad_Name", &text("Bad_Name", "x"));
    put(&dir, "nofront", "name: nofront\ndescription: x\n");
    put(&dir, "noname", "---\ndescription: x\n---\nbody\n");
    put(&dir, "differs", &text("other", "x"));
    put(&dir, "nodesc", "---\nname: nodesc\n---\nbody\n");
    put(
        &dir,
        "block",
        "---\nname: block\ndescription: >\n  two\n  lines\n---\nbody\n",
    );
    put(&dir, "long", &text("long", &chars(1025)));
    put(
        &dir,
        "nested",
        "---\nname: nested\nmeta:\n  description: no\ndescription: top\n---\nb\n",
    );
    let listing = Folder::at(&dir, Limit::CrossAgent).list().unwrap();
    let file = |n: &str| dir.join(n).join("SKILL.md");
    assert_eq!(
        listing,
        Listing {
            skills: vec![
                entry("good", "Use it."),
                entry("linked", "Linked file."),
                entry("nested", "top"),
            ],
            refused: vec![
                refused(file("Bad_Name"), Flaw::FolderName),
                refused(file("block"), Flaw::DescriptionLines),
                refused(
                    file("differs"),
                    Flaw::NameDiffers {
                        says: "other".into()
                    }
                ),
                refused(dir.join("gone"), Flaw::DeadLink),
                refused(
                    file("long"),
                    Flaw::DescriptionLong {
                        chars: 1025,
                        limit: Limit::CrossAgent
                    }
                ),
                refused(file("nodesc"), Flaw::NoDescription),
                refused(file("nofront"), Flaw::NoFrontMatter),
                refused(file("noname"), Flaw::NoName),
            ],
        }
    );
    assert_eq!(
        listing.refused[4].why.to_string(),
        "description is 1025 characters, at most 1024"
    );
}

#[test]
fn a_short_folder_takes_120_characters_and_refuses_the_121st() {
    let t = Temp::new("short");
    put(t.path(), "ok", &text("ok", &chars(120)));
    put(t.path(), "over", &text("over", &chars(121)));
    let listing = Folder::at(t.path(), Limit::Short).list().unwrap();
    assert_eq!(listing.skills, [entry("ok", &chars(120))]);
    assert_eq!(
        listing.refused[0].why.to_string(),
        "description is 121 characters, at most 120"
    );
}

#[test]
fn a_cross_agent_folder_lists_276_whole_takes_1024_and_refuses_the_1025th() {
    let t = Temp::new("cross");
    put(t.path(), "a", &text("a", &chars(276)));
    put(t.path(), "b", &text("b", &chars(1024)));
    put(t.path(), "c", &text("c", &chars(1025)));
    let folder = Folder::at(t.path(), Limit::CrossAgent);
    let listing = folder.list().unwrap();
    assert_eq!(
        listing.skills,
        [entry("a", &chars(276)), entry("b", &chars(1024))]
    );
    assert_eq!(listing.refused.len(), 1);
    let err = folder.read(&name("c")).unwrap_err().to_string();
    assert!(
        err.ends_with("c/SKILL.md: description is 1025 characters, at most 1024"),
        "{err}"
    );
}

#[test]
fn skill_new_holds_a_description_to_120_characters() {
    assert!(Skill::new(name("x"), &chars(120), "b").is_ok());
    assert_eq!(
        Skill::new(name("x"), &chars(121), "b"),
        Err(Flaw::DescriptionLong {
            chars: 121,
            limit: Limit::Short
        })
    );
}

#[test]
fn a_skill_read_from_a_repo_folder_is_refused_by_a_short_folders_save() {
    let t = Temp::new("cross-save");
    let repo = t.path().join("repo");
    put(&repo, "wide", &text("wide", &chars(200)));
    let skill = Folder::at(&repo, Limit::CrossAgent)
        .read(&name("wide"))
        .unwrap();
    let short = Folder::at(t.path().join("short"), Limit::Short);
    let err = short.save(&skill, None).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Flawed {
                why: Flaw::DescriptionLong {
                    chars: 200,
                    limit: Limit::Short
                },
                ..
            }
        ),
        "{err}"
    );
    assert!(!t.path().join("short/wide").exists());
}

#[test]
fn a_quoted_description_lists_without_its_quotes() {
    let t = Temp::new("quoted");
    put(t.path(), "dq", &text("dq", "\"Verify: run the app.\""));
    put(t.path(), "sq", &text("sq", "'Single: quoted.'"));
    let listing = Folder::at(t.path(), Limit::CrossAgent).list().unwrap();
    assert_eq!(
        listing.skills,
        [
            entry("dq", "Verify: run the app."),
            entry("sq", "Single: quoted.")
        ]
    );
    let made = Skill::new(name("dq"), "\"Verify: run the app.\"", "b").unwrap();
    assert_eq!(made.description(), "Verify: run the app.");
}

#[test]
fn twenty_one_skills_list_twenty_and_refuse_the_last_by_name() {
    let t = Temp::new("count");
    for i in 0..21 {
        let n = format!("s{i:02}");
        put(t.path(), &n, &text(&n, "x"));
    }
    let listing = Folder::at(t.path(), Limit::Short).list().unwrap();
    assert_eq!(listing.skills.len(), 20);
    assert_eq!(listing.skills[19].name.as_ref(), "s19");
    assert_eq!(
        listing.refused,
        [refused(t.path().join("s20/SKILL.md"), Flaw::OverLimit)]
    );
}

#[test]
fn read_of_an_unknown_name_names_the_folder_and_a_bad_name_is_no_name() {
    let t = Temp::new("unknown");
    let err = Folder::at(t.path(), Limit::CrossAgent)
        .read(&name("nope"))
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        format!("no skill nope in {}", t.path().display())
    );
    for bad in ["../x", "a/b", "", "-x", "A"] {
        let err = bad.parse::<Name>().unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("{bad:?} isn't a skill name: lowercase letters, digits and -")
        );
    }
}

#[test]
fn a_folder_of_links_lists_and_reads_as_the_real_folder_and_a_dead_link_is_refused() {
    let t = Temp::new("links");
    let real = t.path().join(".agents/skills");
    let links = t.path().join(".claude/skills");
    put(&real, "release", &text("release", "Cut a release."));
    put(&real, "review", &text("review", "Review a PR."));
    fs::create_dir_all(&links).unwrap();
    symlink("../../.agents/skills/release", links.join("release")).unwrap();
    symlink(real.join("review"), links.join("review")).unwrap();
    let (real, links) = (
        Folder::at(&real, Limit::CrossAgent),
        Folder::at(&links, Limit::CrossAgent),
    );
    assert_eq!(links.list().unwrap(), real.list().unwrap());
    assert_eq!(
        links.read(&name("release")).unwrap(),
        real.read(&name("release")).unwrap()
    );
    symlink("../../.agents/skills/gone", links.path().join("gone")).unwrap();
    assert_eq!(
        links.list().unwrap().refused,
        [refused(links.path().join("gone"), Flaw::DeadLink)]
    );
    assert!(matches!(
        links.read(&name("gone")),
        Err(Error::Flawed {
            why: Flaw::DeadLink,
            ..
        })
    ));
}

fn repo_folder(start: &Path) -> PathBuf {
    let folder = Folder::of_repo(start).unwrap();
    assert_eq!(folder.limit(), Limit::CrossAgent);
    folder.path().to_owned()
}

#[test]
fn of_repo_walks_up_to_the_folder_holding_git_a_folder_or_a_file() {
    let t = Temp::new("repo");
    let clone = t.path().join("clone");
    fs::create_dir_all(clone.join(".git")).unwrap();
    fs::create_dir_all(clone.join("src/api")).unwrap();
    assert_eq!(repo_folder(&clone.join("src/api")), clone.join(REPO));
    assert_eq!(repo_folder(&clone), clone.join(".agents/skills"));
    let worktree = t.path().join("worktree");
    fs::create_dir_all(worktree.join("sub")).unwrap();
    fs::write(worktree.join(".git"), "gitdir: elsewhere\n").unwrap();
    assert_eq!(repo_folder(&worktree.join("sub")), worktree.join(REPO));
    let none = Path::new("/shed-skills-no-repo/a");
    let err = Folder::of_repo(none).unwrap_err();
    assert_eq!(
        err.to_string(),
        "/shed-skills-no-repo/a is in no git repository: name the skill folder with --from"
    );
}

#[test]
fn save_renames_by_replaces_refuses_a_21st_and_remove_drops_a_link_not_its_target() {
    let t = Temp::new("save");
    let folder = Folder::at(t.path().join("skills"), Limit::Short);
    let one = Skill::new(name("one"), "First.", "Do one.\n\n").unwrap();
    folder.save(&one, None).unwrap();
    assert_eq!(
        fs::read_to_string(t.path().join("skills/one/SKILL.md")).unwrap(),
        "---\nname: one\ndescription: First.\n---\nDo one.\n"
    );
    assert!(matches!(folder.save(&one, None), Err(Error::Taken(_))));
    let two = Skill::new(name("two"), "Second.", "Do two.").unwrap();
    let old = folder.check(&two, Some(&name("one"))).unwrap();
    assert_eq!(old, one.file());
    folder.save(&two, Some(&name("one"))).unwrap();
    assert_eq!(folder.list().unwrap().skills, [entry("two", "Second.")]);
    for i in 1..20 {
        let n = format!("s{i:02}");
        folder
            .save(&Skill::new(name(&n), "x", "b").unwrap(), None)
            .unwrap();
    }
    let extra = Skill::new(name("extra"), "x", "b").unwrap();
    assert!(matches!(folder.save(&extra, None), Err(Error::Full)));
    let target = t.path().join("target");
    put(&target, "linked", &text("linked", "x"));
    let links = Folder::at(t.path().join("links"), Limit::Short);
    fs::create_dir_all(links.path()).unwrap();
    symlink(target.join("linked"), links.path().join("linked")).unwrap();
    links.remove(&name("linked")).unwrap();
    assert!(!links.path().join("linked").exists());
    assert!(target.join("linked/SKILL.md").is_file());
    folder.remove(&name("two")).unwrap();
    assert!(matches!(
        folder.read(&name("two")),
        Err(Error::NoSkill { .. })
    ));
}
