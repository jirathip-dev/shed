use super::{Entry, Registry, not_found};
use crate::lane::sessions;
use shed_proto::{EventKind, Parent, RpcError, RunParams, TerminalInfo};
use std::collections::BTreeMap;
use std::fs;

pub(super) fn recipe(p: &RunParams) -> String {
    let (name, labels, parent, warm) = (None, BTreeMap::new(), None, false);
    let recipe = RunParams {
        name,
        id: None,
        replace: false,
        labels,
        parent,
        warm,
        ..p.clone()
    };
    serde_json::to_string(&recipe).unwrap_or_default()
}

impl Entry {
    pub(super) fn ready(&self, recipe: &str, tools: Option<&shed_proto::Tools>) -> bool {
        self.recipe.as_deref() == Some(recipe)
            && self.tools.as_ref() == tools
            && self.info.session.is_some()
    }
}

impl Registry {
    pub(super) fn take(
        &mut self,
        spare: &str,
        (name, id): (String, String),
        labels: BTreeMap<String, String>,
        parent: Option<Parent>,
        source: &str,
    ) -> Result<TerminalInfo, RpcError> {
        let mut entry = self.entries.remove(spare).ok_or_else(|| not_found(spare))?;
        for (from, to) in self.files(spare).into_iter().zip(self.files(&name)) {
            if let (Some(from), Some(to)) = (from, to) {
                fs::rename(from, to).ok();
            }
        }
        (entry.info.name, entry.info.labels, entry.info.parent) = (name.clone(), labels, parent);
        entry.info.id = id;
        (entry.recipe, entry.was) = (None, Some(spare.to_owned()));
        entry.info.source = Some(source.to_owned());
        if let Some(session) = &mut entry.info.session {
            session.ready_ms = Some(0);
        }
        if let Some(term) = entry.term.clone() {
            let text = shed_proto::frame(&shed_proto::Input::Name(name.clone()));
            shed_core::host::spawn(move || term.write(text.as_bytes()).ok());
        }
        self.events.emit(&entry.info, EventKind::Started);
        let info = entry.info.clone();
        self.entries.insert(name.clone(), entry);
        self.stamp_session(&name, sessions::BRIEF);
        Ok(self.saved(info))
    }

    pub(super) fn spares(&self) -> impl Iterator<Item = &Entry> {
        let running = |e: &&Entry| e.live() && !e.killing;
        self.entries
            .values()
            .filter(|e| e.recipe.is_some())
            .filter(running)
    }

    pub(crate) fn warm_up(&mut self, p: RunParams, source: &str) -> Option<String> {
        let recipe = recipe(&p);
        let same = self.spares().any(|e| e.recipe.as_ref() == Some(&recipe));
        if same || self.spares().count() >= crate::config::warm_max() {
            return None;
        }
        let free = |n: &String| !self.entries.contains_key(n) && self.named(n) == *n;
        let mut names = (1..=2 * self.entries.len() + 1).map(|n| format!(".warm-{n}"));
        let name = names.find(free)?;
        let labels = BTreeMap::new();
        let (parent, warm) = (None, false);
        let p = RunParams {
            name: Some(name.clone()),
            labels,
            parent,
            warm,
            ..p
        };
        self.run(p, source).ok()?;
        self.entries.get_mut(&name)?.recipe = Some(recipe);
        Some(name)
    }

    pub(crate) fn stale_spares(&self) -> Vec<String> {
        let (now, idle) = (shed_core::clock::now(), crate::config::warm_idle());
        let stale = |e: &&Entry| {
            e.started
                .is_none_or(|t| now.saturating_duration_since(t) >= idle)
        };
        self.spares()
            .filter(stale)
            .map(|e| e.info.name.clone())
            .collect()
    }
}
