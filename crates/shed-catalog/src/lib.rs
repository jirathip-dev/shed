use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use shed_proto_agents::{Addr, AgentInfo, Provider, Session, Switch};
use toml::Table;

const BUILT_IN: &[(&str, &[(&str, &str)])] = include!(concat!(env!("OUT_DIR"), "/providers.rs"));

static BUILT_IN_CACHE: OnceLock<Catalog> = OnceLock::new();

/// One record and where its top layer came from: `built-in`, a file's path, or `app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The record.
    pub provider: Provider,
    /// Where it came from.
    pub source: String,
}

/// The records, by agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    entries: BTreeMap<String, Entry>,
}

impl Catalog {
    /// A shared reference to the built-in records, parsed once per process.
    #[must_use]
    pub fn built_in_ref() -> &'static Self {
        BUILT_IN_CACHE.get_or_init(|| {
            let mut catalog = Self::default();
            for (agent, parts) in BUILT_IN {
                joined(agent, parts)
                    .and_then(|row| catalog.put(agent, row, "built-in"))
                    .ok();
            }
            catalog
        })
    }

    /// The records compiled in; no server, no file.
    #[must_use]
    pub fn built_in() -> Self {
        Self::built_in_ref().clone()
    }

    #[must_use]
    pub fn load(dir: &Path) -> (Self, Vec<String>) {
        let mut catalog = Self::built_in();
        let mut bad = Vec::new();
        let mut files: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension() == Some("toml".as_ref()))
            .collect();
        if files.is_empty() {
            return (catalog, bad);
        }
        files.sort();
        for path in &files {
            let agent = path.file_stem().unwrap_or_default().to_string_lossy();
            let source = path.display().to_string();
            let read = fs::read_to_string(path).map_err(|e| e.to_string());
            if let Err(e) = read
                .and_then(|text| parsed(&text))
                .and_then(|row| catalog.put(&agent, row, &source))
            {
                bad.push(format!("{source}: {e}"));
            }
        }
        (catalog, bad)
    }

    /// The records a server holds, from its answer to `agents`, the keys it leaves out for an older client built in.
    #[must_use]
    pub fn served(agents: &[AgentInfo]) -> Self {
        let ids: BTreeSet<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        let built_in = Self::built_in_ref();
        let entry = |a: &AgentInfo| {
            let mut provider = a.provider.clone()?;
            if let Some(own) = built_in.by_id(&provider.id) {
                provider.session = provider.session.or_else(|| own.session.clone());
                provider.calls = provider.calls.or_else(|| own.calls.clone());
                provider.limit_errors = provider.limit_errors.or_else(|| own.limit_errors.clone());
            }
            let agent = Some(provider.agent.clone())
                .filter(|n| !n.is_empty() && (*n == a.id || !ids.contains(n.as_str())));
            let source = a.source.clone().unwrap_or_default();
            Some((
                agent.unwrap_or_else(|| a.id.clone()),
                Entry { provider, source },
            ))
        };
        Self {
            entries: agents.iter().filter_map(entry).collect(),
        }
    }

    pub fn over(mut self, agent: &str, toml: &str) -> Result<Self, String> {
        parsed(toml)
            .and_then(|row| self.put(agent, row, "app"))
            .map_err(|e| format!("{agent}: {e}"))?;
        Ok(self)
    }

    /// The record of ACP agent `id`.
    #[must_use]
    pub fn by_id(&self, id: &str) -> Option<&Provider> {
        self.iter().map(|e| &e.provider).find(|p| p.id == id)
    }

    /// The record of the program named `agent`.
    #[must_use]
    pub fn by_agent(&self, agent: &str) -> Option<&Provider> {
        self.iter().map(|e| &e.provider).find(|p| p.agent == agent)
    }

    /// Every record, by agent.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    fn put(&mut self, agent: &str, row: Table, source: &str) -> Result<(), String> {
        let below = self
            .entries
            .get(agent)
            .map(|e| Table::try_from(&e.provider));
        let mut table = below
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        table.extend(row);
        if table
            .get("id")
            .and_then(toml::Value::as_str)
            .is_none_or(str::is_empty)
        {
            table.insert("id".to_owned(), agent.into());
        }
        let provider: Provider = table
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        let keys = provider
            .execute
            .iter()
            .flat_map(|e| [&e.command_keys, &e.cwd_keys]);
        if keys
            .into_iter()
            .any(|k| k.is_empty() || k.iter().any(String::is_empty))
        {
            return Err(format!(
                "{}: [execute] command_keys and cwd_keys each need one key or more, none empty",
                provider.id
            ));
        }
        if let Some(session) = &provider.session {
            checked(session).map_err(|e| format!("{}: [session] {e}", provider.id))?;
        }
        let source = source.to_owned();
        self.entries
            .insert(agent.to_owned(), Entry { provider, source });
        Ok(())
    }
}

fn checked(session: &Session) -> Result<(), String> {
    for (builtin, switch) in &session.builtins {
        let own = |b| {
            matches!(
                session.builtins.get(b),
                Some(Switch::Tools(_) | Switch::Flag(_))
            )
        };
        match switch {
            Switch::With(other) if !own(other) => {
                return Err(format!(
                    "{builtin:?} goes with {other:?}, which has no switch of its own"
                ));
            }
            Switch::Tools(_) if session.tools.is_none() => {
                return Err(format!(
                    "{builtin:?} is switched by tools, and there is no [session.tools]"
                ));
            }
            _ => {}
        }
    }
    let mut writes: Vec<(&Addr, bool)> = Vec::new();
    for set in [
        session.brief.as_ref().map(|b| &b.set),
        session.hide.as_ref().map(|h| &h.set),
    ]
    .into_iter()
    .chain([session.ask.as_ref().map(|a| &a.set)])
    .flatten()
    {
        writes.extend(set.iter().map(|(addr, value)| (addr, value.is_string())));
    }
    writes.extend(session.brief.as_ref().map(|b| (&b.at, true)));
    writes.extend(session.tools.as_ref().map(|t| (&t.at, false)));
    writes.extend(
        session
            .ask
            .as_ref()
            .and_then(|a| a.list.as_ref())
            .map(|l| (&l.at, false)),
    );
    writes.extend(session.settings.as_ref().map(|at| (at, false)));
    writes.extend(session.builtins.values().filter_map(|s| match s {
        Switch::Flag(at) => Some((at, false)),
        _ => None,
    }));
    let (mut plain, mut object) = (BTreeSet::new(), BTreeSet::new());
    for (addr, is_text) in writes {
        match addr {
            Addr::Env { var, path } if path.is_empty() => {
                if !is_text {
                    return Err(format!("{addr} is a variable and takes text only"));
                }
                plain.insert(var);
            }
            Addr::Env { var, .. } => {
                object.insert(var);
            }
            Addr::Meta(_) => {}
        }
    }
    match plain.intersection(&object).next() {
        Some(var) => Err(format!("env.{var} is set both as text and as an object")),
        None => Ok(()),
    }
}

fn parsed(text: &str) -> Result<Table, String> {
    text.parse().map_err(|e: toml::de::Error| e.to_string())
}

fn joined(agent: &str, parts: &[(&str, &str)]) -> Result<Table, String> {
    let mut table = Table::new();
    let mut set_by = BTreeMap::new();
    for (part, text) in parts {
        let row = parsed(text).map_err(|e| format!("{agent}: {part}.toml: {e}"))?;
        for (key, value) in row {
            if let Some(other) = set_by.insert(key.clone(), part) {
                return Err(format!(
                    "{agent}: `{key}` is set by {part}.toml and {other}.toml"
                ));
            }
            table.insert(key, value);
        }
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::{BUILT_IN, Catalog, joined};

    #[test]
    fn every_built_in_record_joins_its_parts_and_parses() {
        let mut catalog = Catalog::default();
        for (agent, parts) in BUILT_IN {
            let put = joined(agent, parts).and_then(|row| catalog.put(agent, row, "built-in"));
            assert_eq!(put, Ok(()), "{agent}");
        }
        assert_eq!(catalog, Catalog::built_in());
    }

    #[test]
    fn a_key_two_parts_set_is_refused_naming_both() {
        let parts = [("accounts", "login = \"a\""), ("agent", "login = \"b\"")];
        assert_eq!(
            joined("x", &parts),
            Err("x: `login` is set by agent.toml and accounts.toml".to_owned())
        );
    }
}
