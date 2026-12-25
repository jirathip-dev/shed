use shed_proto::tools::Source;
use shed_proto::{Ref, Server, Tools};

use crate::tools::{Look, Proxied};

pub(crate) struct Fake;

impl Look for Fake {
    fn secret(&self, _scope: Option<&str>, name: &str) -> bool {
        name == "SAVED"
    }

    fn env(&self, name: &str) -> bool {
        name == "SET"
    }

    fn program(&self, command: &str) -> bool {
        ["npx", "deno"].contains(&command)
    }
}

pub(crate) fn http(name: &str, headers: &[(&str, Ref)], tools: Option<&[&str]>) -> Server {
    Server {
        name: name.to_owned(),
        source: Source::Http {
            url: format!("https://{name}.example/mcp"),
            headers: (headers.iter())
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
        },
        tools: tools.map(|t| t.iter().map(|s| (*s).to_owned()).collect()),
        keys: None,
    }
}

pub(crate) fn stdio(name: &str, command: &str) -> Server {
    Server {
        name: name.to_owned(),
        source: Source::Stdio {
            command: command.to_owned(),
            args: vec!["--x".to_owned()],
            env: [("MODE".to_owned(), Ref::Plain("dev".to_owned()))].into(),
        },
        tools: None,
        keys: None,
    }
}

pub(crate) fn tools() -> Tools {
    Tools {
        servers: vec![
            http("open", &[("X-Plain", Ref::Plain("yes".to_owned()))], None),
            http("filtered", &[], Some(&["read"])),
            http(
                "keyed",
                &[("Authorization", Ref::Secret("SAVED".to_owned()))],
                None,
            ),
            stdio("files", "npx"),
        ],
        clis: Vec::new(),
        keys: Some("drover/app".to_owned()),
        overrides: Vec::new(),
    }
}

pub(crate) const PROXIED: Proxied<'static> = Proxied {
    exe: "/bin/shed",
    socket: "/run/shed.sock",
    terminal: "lane",
};
