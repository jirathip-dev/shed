use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use farrier_service::{Env, Runner, Service};
use shed_host::{config, host, runner};

const TOOLS: &str = "SHED_SERVICE_TOOLS";

pub fn env() -> anyhow::Result<Env> {
    let mut env = Env::host().context("this host's job manager")?;
    env.runner = Some(Runner(Arc::new(|name, args, _| run(name, args))));
    if host::given().is_some() {
        let folder = |key| config::var_os(key).map(PathBuf::from);
        env.home = folder("HOME").context("$HOME")?;
        env.config_home = folder("XDG_CONFIG_HOME").unwrap_or_else(|| env.home.join(".config"));
    }
    Ok(env)
}

fn run(name: &str, args: &[String]) -> io::Result<(bool, String)> {
    let under_test = cfg!(debug_assertions) || config::var_os("CARGO_MANIFEST_DIR").is_some();
    let tools = config::var_os(TOOLS).map(PathBuf::from);
    let ran = runner::output(tool(tools, under_test, name)?, args, &[])?;
    let text = [ran.stdout, ran.stderr].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    Ok((ran.status.success(), text))
}

fn tool(tools: Option<PathBuf>, under_test: bool, name: &str) -> io::Result<PathBuf> {
    match tools {
        Some(folder) if folder.is_absolute() => Ok(folder.join(name)),
        Some(folder) => {
            let folder = folder.display();
            Err(io::Error::other(format!(
                "${TOOLS} = {folder}: not an absolute folder"
            )))
        }
        None if under_test => Err(io::Error::other(format!(
            "a debug build, or one cargo runs, uses only the service manager in ${TOOLS}"
        ))),
        None => Ok(name.into()),
    }
}

pub fn strayed(service: &Service) -> Option<String> {
    let (file, _) = service.files().into_iter().next()?;
    if file.extension()? != "plist" {
        return None;
    }
    let commands = service.commands();
    let mut words = commands.restart.split_whitespace();
    let (name, target) = (words.next()?, words.next_back()?);
    let (loaded, said) = run(name, &["print".to_owned(), target.to_owned()]).ok()?;
    let runs = registered(&said).filter(|_| loaded)?;
    let wants = named(&std::fs::read_to_string(&file).ok()?)?;
    (runs != wants).then(|| {
        format!(
            "{} runs {runs}, not {wants} as in {}; fix: {} && {}",
            service.label(),
            file.display(),
            commands.unload,
            commands.load
        )
    })
}

fn registered(said: &str) -> Option<&str> {
    said.lines()
        .find_map(|l| l.trim().strip_prefix("program = "))
}

fn named(plist: &str) -> Option<String> {
    let (_, args) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, first) = args.split_once("<string>")?;
    let (program, _) = first.split_once("</string>")?;
    let plain = program.replace("&lt;", "<").replace("&gt;", ">");
    Some(plain.replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{named, registered, tool};

    #[test]
    fn bug_892_a_test_build_takes_its_tool_by_absolute_path_or_not_at_all() {
        let fake = tool(Some("/tmp/a::b".into()), true, "ctl").expect("the fake");
        assert_eq!(fake, Path::new("/tmp/a::b/ctl"));
        for under_test in [true, false] {
            for folder in ["", "fake-bin"] {
                let refused = tool(Some(folder.into()), under_test, "ctl");
                assert!(refused.is_err(), "{folder:?}: {refused:?}");
            }
        }
        let refused = tool(None, true, "ctl").expect_err("no fake named");
        assert!(refused.to_string().contains("$SHED_SERVICE_TOOLS"));
        assert_eq!(
            tool(None, false, "ctl").expect("PATH's"),
            PathBuf::from("ctl")
        );
    }

    #[test]
    fn the_registered_program_and_the_plist_s_are_read_from_their_texts() {
        let said = "gui/501/dev.shed.serve = {\n\tpath = /a/b.plist\n\n\tprogram = /x y/shed\n\
                    \targuments = {\n\t\t/x y/shed\n\t\tserve\n\t}\n}\n";
        assert_eq!(registered(said), Some("/x y/shed"));
        assert_eq!(registered("Could not find service"), None);
        let plist = "<key>Label</key>\n  <string>dev.shed.serve</string>\n  \
                     <key>ProgramArguments</key>\n  <array>\n    <string>/a &amp;lt; &lt;b/shed</string>\n    \
                     <string>serve</string>\n  </array>\n";
        assert_eq!(named(plist).as_deref(), Some("/a &lt; <b/shed"));
        assert_eq!(named("bplist00"), None);
    }
}
