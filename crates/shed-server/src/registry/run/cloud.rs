use super::check;
use crate::cloud::PreparedCloud;
use crate::lane::launch;
use crate::lane::order::Order;
use crate::registry::{Change, Entry, Registry};
use shed_cloud::Swept;
use shed_proto::flow::terminal::{Action, Fact, Terminal as Table};
use shed_proto::flow::{Do, Table as _};
use shed_proto::{CloudInfo, ErrorCode, RpcError, RunParams, TerminalInfo};
use std::path::Path;

impl Registry {
    pub(super) fn vet(&mut self, p: &RunParams) -> Result<Option<TerminalInfo>, RpcError> {
        let mut p = p.clone();
        check::options(&p)?;
        crate::lane::portable::prepare(&self.path, &mut p, false)?;
        if let Some(info) = self.same_run(&p) {
            return Ok(Some(info));
        }
        launch::lane(&mut p, &self.path, &self.providers)?;
        check::checked(&p)?;
        self.parent(&mut p)?;
        self.tools(&mut p)?;
        self.unreserved(&p)?;
        self.name_free(p.name.as_deref(), p.replace)?;
        Ok(None)
    }

    fn name_free(&mut self, name: Option<&str>, replace: bool) -> Result<(), RpcError> {
        let Some(name) = name else {
            return Ok(());
        };
        let fact = if replace { Fact::Replace } else { Fact::Run };
        let life = self.entries.get(name).map(Entry::life);
        match life.map(|life| Table::row(life, fact).act) {
            Some(Do::Act(Action::Restart)) => Ok(()),
            Some(Do::Act(_) | Do::Nothing | Do::Never) => {
                Err(RpcError::new(ErrorCode::NameTaken, name))
            }
            Some(Do::Refuse(_)) | None => self.new_name(Some(name.to_owned()), replace).map(drop),
        }
    }

    pub(crate) fn lane_on_vm(&self, ours: impl Fn(&str) -> bool) -> bool {
        let ours = |e: &Entry| crate::cloud::on_vm(&e.info) && ours(&e.info.id);
        self.entries.values().any(|e| e.live() && ours(e))
    }

    pub(crate) fn vms_ended(&mut self) {
        for entry in self.entries.values_mut().filter(|e| !e.live()) {
            self.log.append(entry, Change::VmEnded);
        }
    }

    pub(crate) fn lanes_without(&self, swept: &Swept) -> Vec<(TerminalInfo, bool)> {
        let on = |e: &&Entry| {
            let gone = if e.live() {
                &swept.expired
            } else {
                &swept.gone
            };
            let vm = e.info.cloud.as_ref().map(|c| &c.name);
            crate::cloud::on_vm(&e.info) && vm.is_some_and(|vm| gone.contains(vm))
        };
        let lanes = self.entries.values().filter(on);
        lanes.map(|e| (e.view(), e.live())).collect()
    }
}

pub(super) type Placed = (Option<CloudInfo>, Option<shed_cloud::Machine>);

pub(super) fn place(
    cloud: Option<PreparedCloud>,
    order: Option<&mut Order>,
    (state, name, id): (&Path, &str, &str),
) -> Result<Placed, RpcError> {
    match cloud {
        Some(PreparedCloud::Cloud(ready)) => {
            let (info, vm, hold) = ready.sign(state, (name, id))?;
            if let Some(order) = order {
                order.cloud = Some(vm);
            }
            Ok((Some(info), Some(hold)))
        }
        Some(PreparedCloud::FallbackHost(info)) => Ok((Some(info), None)),
        None => Ok((None, None)),
    }
}
