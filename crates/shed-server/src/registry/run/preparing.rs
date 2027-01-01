use super::info;
use crate::registry::Registry;
use shed_proto::flow::Life;
use shed_proto::{
    CloudInfo, ErrorCode, LsParams, Reported, RpcError, RunParams, SOURCE, TerminalInfo,
};

const NOTE: &str = "preparing its cloud machine: the setup script runs";

pub(in crate::registry) struct Reserved {
    name: String,
    lane: Option<TerminalInfo>,
}

fn busy(code: ErrorCode, name: &str, id: &str) -> RpcError {
    let why = format!("{name} is preparing its cloud machine (run {id})");
    RpcError::new(code, why)
}

fn has_id(info: &TerminalInfo) -> RpcError {
    let why = format!("{} already has the run id {}", info.name, info.id);
    let data = serde_json::json!({"id": info.id, "flow": info.flow});
    RpcError::new(ErrorCode::NameTaken, why).with_data(data)
}

impl Registry {
    pub(crate) fn admit(&mut self, p: &RunParams) -> Result<Option<TerminalInfo>, RpcError> {
        let same = self.vet(p)?;
        if let (None, Some(id)) = (&same, &p.id) {
            let name = p.name.clone().unwrap_or_else(|| self.next_name());
            self.reserve(id, name);
        }
        Ok(same)
    }

    fn reserve(&mut self, id: &str, name: String) {
        let held = Reserved { name, lane: None };
        self.preparing.insert(id.to_owned(), held);
    }

    pub(crate) fn prepare(&mut self, mut p: RunParams, on: CloudInfo, source: &str) {
        let id = p.id.take().unwrap_or_default();
        let Some(held) = self.preparing.get_mut(&id) else {
            return;
        };
        p.labels.remove(SOURCE);
        let flow = crate::flows::placed(Life::Starting, shed_core::clock::unix_now());
        let flags = (false, false, false);
        let mut lane = info::running(p, (held.name.clone(), id), flow, None, flags, source);
        lane.cloud = Some(on);
        lane.reported = Some(Reported {
            state: "working".to_owned(),
            note: Some(NOTE.to_owned()),
            ..Reported::default()
        });
        held.lane = Some(lane);
    }

    pub(crate) fn release(&mut self, id: &str) {
        self.preparing.remove(id);
    }

    pub(crate) fn shown(&self, name: &str) -> Result<TerminalInfo, RpcError> {
        let lane = self.still_preparing().find(|t| t.name == name);
        lane.map_or_else(|| self.get(name), |lane| Ok(lane.clone()))
    }

    pub(crate) fn settled(&self, name: &str) -> Result<(), RpcError> {
        let lane = self.still_preparing().find(|t| t.name == name);
        lane.map_or(Ok(()), |t| {
            Err(busy(ErrorCode::NoSuchTerminal, name, &t.id))
        })
    }

    pub(super) fn free_id(&mut self, asked: Option<String>) -> String {
        let given = asked.is_some();
        let mut id = self.run_id(asked);
        while !given && self.id_taken(&id) {
            id = self.run_id(None);
        }
        id
    }

    fn id_taken(&self, id: &str) -> bool {
        self.preparing.contains_key(id) || self.entries.values().any(|e| e.info.id == id)
    }

    pub(crate) fn listed(&self, p: &LsParams) -> Vec<TerminalInfo> {
        let mut list = self.ls(p);
        for lane in self.still_preparing() {
            list.retain(|t| t.name != lane.name);
            if crate::registry::asked(p, lane) {
                list.push(lane.clone());
            }
        }
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    fn still_preparing(&self) -> impl Iterator<Item = &TerminalInfo> {
        let runs = |t: &TerminalInfo| {
            let named = self.entries.get(&t.name);
            named.is_some_and(|e| e.live() || e.info.id == t.id)
        };
        let lanes = self.preparing.values().filter_map(|r| r.lane.as_ref());
        lanes.filter(move |t| !runs(t))
    }

    pub(super) fn unreserved(&self, p: &RunParams) -> Result<(), RpcError> {
        let taken = |(id, held): &(&String, &Reserved)| {
            p.id.as_ref() == Some(*id) || p.name.as_ref() == Some(&held.name)
        };
        if let Some((id, held)) = self.preparing.iter().find(taken) {
            return Err(busy(ErrorCode::NameTaken, &held.name, id));
        }
        let mut entries = self.entries.values();
        match entries.find(|e| p.id.as_ref() == Some(&e.info.id)) {
            Some(e) => Err(has_id(&e.info)),
            None => Ok(()),
        }
    }

    pub(super) fn claim(
        &self,
        p: &mut RunParams,
        prepared: bool,
    ) -> Result<Option<String>, RpcError> {
        let held = p.id.as_ref().and_then(|id| self.preparing.get(id));
        if let Some(held) = held.filter(|_| prepared) {
            return Ok(Some(held.name.clone()));
        }
        self.unreserved(p)?;
        let free = || (!self.preparing.is_empty()).then(|| self.next_name());
        Ok(p.name.take().or_else(free))
    }

    fn next_name(&self) -> String {
        let taken =
            |n: &str| self.entries.contains_key(n) || self.preparing.values().any(|r| r.name == n);
        let most = self.entries.len() + self.preparing.len() + 1;
        let mut names = (1..=most).map(|n| format!("t{n}"));
        names.find(|n| !taken(n)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::registry::tests::{dir, sleeper};
    use crate::registry::{GRACE, Registry};
    use serde_json::json;
    use shed_proto::flow::Life;
    use shed_proto::{CloudInfo, CloudPlace, ErrorCode, EventKind, LsParams, RpcError};
    use std::sync::Arc;

    fn registry(name: &str) -> Registry {
        let path = dir(name).join("state.json");
        Registry::load(&path, std::path::Path::new("shed.sock"), Vec::new()).unwrap()
    }

    fn prepare(registry: &mut Registry, name: &str, id: &str) {
        let on = CloudInfo {
            place: CloudPlace::Cloud,
            name: "vm".to_owned(),
            provider: None,
            workspace: None,
            key_id: None,
            ended: None,
        };
        let p = json!({"name": name, "id": id, "cwd": "/", "cmd": []});
        registry.prepare(serde_json::from_value(p).unwrap(), on, "test");
    }

    #[test]
    fn a_host_run_never_gets_the_id_a_cloud_run_holds() {
        let mut registry = registry("preparing-id");
        let now = shed_core::clock::unix_now();
        let held: Vec<String> = (now..now + 600).map(|t| format!("{t:x}0001")).collect();
        for id in &held {
            registry.reserve(id, "cloud".to_owned());
        }
        let mut run = || {
            let p = json!({"cwd": "/", "cmd": ["true"]});
            let p = serde_json::from_value(p).unwrap();
            registry.run(p, "test").unwrap().id
        };
        let first = run();
        assert!(!held.contains(&first) && first.ends_with("0002"), "{first}");
        assert!(run().ends_with("0003"));
    }

    #[tokio::test]
    async fn a_run_id_is_one_terminal_s_until_that_terminal_is_removed() {
        let mut registry = registry("one-run-id");
        let run = |registry: &mut Registry, name: &str| {
            let p = json!({"name": name, "id": "one", "replace": true, "cwd": "/", "cmd": ["sleep", "100"]});
            registry.run(serde_json::from_value(p).unwrap(), "test")
        };
        let end = |registry: &mut Registry, name: &str| {
            let term = Arc::clone(registry.live(name).unwrap());
            registry.kill(name).unwrap();
            let status = term.kill(GRACE).unwrap();
            registry.ended(name, &term, status);
        };
        let first = run(&mut registry, "first").unwrap();
        for life in [Life::Running, Life::Gone] {
            let taken = run(&mut registry, "second").unwrap_err();
            assert_eq!(taken.code, ErrorCode::NameTaken.code());
            let why = "first already has the run id one";
            assert!(taken.message.contains(why), "{taken}");
            assert_eq!(taken.data.unwrap()["flow"]["state"], json!(life));
            let again = run(&mut registry, "first").unwrap();
            assert_eq!((again.id, again.flow.state), (first.id.clone(), life));
            if life == Life::Running {
                end(&mut registry, "first");
            }
        }
        assert_eq!(registry.ls(&LsParams::default()).len(), 1);
        registry.rm("first").unwrap().1();
        let second = run(&mut registry, "second").unwrap();
        assert_eq!(
            (second.name.as_str(), second.id.as_str()),
            ("second", "one")
        );
        end(&mut registry, "second");
    }

    type Ask = fn(&mut Registry) -> Result<(), RpcError>;

    macro_rules! ask {
        ($call:ident, $p:tt) => {
            |r| {
                r.$call(serde_json::from_value(json!($p)).unwrap())
                    .map(drop)
            }
        };
    }

    #[test]
    fn no_call_reaches_the_terminal_a_preparing_lane_replaces() {
        let mut registry = registry("preparing-replace");
        sleeper(&mut registry, "lane");
        registry.lost("lane");
        let old = registry.get("lane").unwrap().id;
        registry.reserve("other", "lane".to_owned());
        prepare(&mut registry, "lane", "other");
        let asks: [(&str, Ask); 14] = [
            ("read", ask!(read, {"name": "lane"})),
            ("send", ask!(send, {"name": "lane", "text": "hi"})),
            ("input", ask!(typed, {"name": "lane", "text": "hi"})),
            ("keys", |r| {
                let p = json!({"name": "lane", "keys": ["Enter"]});
                r.keys(&serde_json::from_value(p).unwrap(), false).map(drop)
            }),
            ("resize", |r| {
                let p = json!({"name": "lane", "rows": 9, "cols": 9});
                r.resize(&serde_json::from_value(p).unwrap())
            }),
            ("state", ask!(state, {"name": "lane", "state": "done"})),
            ("mode", ask!(mode, {"name": "lane", "mode": "plan"})),
            ("model", ask!(model, {"name": "lane", "model": "smart"})),
            ("emit", |r| {
                let kind = EventKind::Text {
                    text: "hi".to_owned(),
                    parent_call: None,
                };
                r.emit(shed_proto::EmitParams {
                    name: "lane".to_owned(),
                    kind,
                    replay: false,
                })
            }),
            ("get", |r| r.get("lane").map(drop)),
            ("wait", |r| r.to_wait("lane").map(drop)),
            ("attach", |r| r.attach("lane").map(drop)),
            ("label.set", |r| {
                r.set_labels("lane", &["k=v".to_owned()]).map(drop)
            }),
            ("procs", |r| r.procs("lane", &[]).map(drop)),
        ];
        for (call, ask) in asks {
            let e = ask(&mut registry).expect_err(call).to_string();
            let why = "lane is preparing its cloud machine (run other)";
            assert!(e.contains(why), "{call}: {e}");
        }
        assert_eq!(registry.shown("lane").unwrap().id, "other");
        registry.release("other");
        assert_eq!(registry.get("lane").unwrap().id, old);
        assert_eq!(registry.get("lane").unwrap().labels.get("k"), None);
        assert_eq!(registry.rm("lane").unwrap().0.id, old);
    }

    #[test]
    fn a_preparing_lane_never_hides_a_live_one_of_its_name() {
        let mut registry = registry("preparing");
        sleeper(&mut registry, "lane");
        let states = |registry: &Registry| {
            let listed = registry.listed(&LsParams::default());
            assert_eq!(listed.len(), 1, "{listed:?}");
            let shown = registry.shown("lane").unwrap();
            assert_eq!(shown.id, listed[0].id);
            shown.flow.state
        };
        registry.reserve("other", "lane".to_owned());
        assert_eq!(states(&registry), Life::Running);
        prepare(&mut registry, "lane", "other");
        assert_eq!(states(&registry), Life::Running);
        registry.lost("lane");
        assert_eq!(states(&registry), Life::Starting);
        registry.release("other");
        assert_ne!(states(&registry), Life::Starting);
    }
}
