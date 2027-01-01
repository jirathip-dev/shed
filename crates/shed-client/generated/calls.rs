calls! {
fn account_add(&self, params: &proto::AccountAdd) -> Result<proto::Account, Error> {
    typed(self, Method::AccountAdd, params)
}

fn account_answer(&self, params: &proto::AccountAnswer) -> Result<(), Error> {
    unit(self, Method::AccountAnswer, params)
}

fn account_login(&self, params: &proto::AccountLogin) -> Result<proto::Login, Error> {
    typed(self, Method::AccountLogin, params)
}

fn accounts(&self, provider: Option<&str>) -> Result<Vec<proto::Account>, Error> {
    let provider = provider.map(str::to_owned);
    typed(
        self,
        Method::AccountLs,
        &proto::AccountsParams {
            provider,
            machine: None,
        },
    )
}

fn account_rm(&self, provider: &str, name: &str) -> Result<(), Error> {
    unit(self, Method::AccountRm, &account(provider, name))
}

fn account_set(&self, params: &proto::AccountSet) -> Result<proto::Account, Error> {
    typed(self, Method::AccountSet, params)
}

fn account_status(&self, provider: &str, name: &str) -> Result<proto::Account, Error> {
    typed(self, Method::AccountStatus, &account(provider, name))
}

fn account_use(&self, provider: &str, name: Option<&str>) -> Result<proto::AccountMoves, Error> {
    let (provider, name) = (provider.to_owned(), name.map(str::to_owned));
    typed(
        self,
        Method::AccountUse,
        &proto::AccountUse {
            provider,
            name,
            machine: None,
        },
    )
}

fn agents(&self) -> Result<Vec<proto::AgentInfo>, Error> {
    typed(self, Method::Agents, &serde_json::Map::new())
}

fn matched(&self, id: &str, text: &str) -> Result<proto::Matched, Error> {
    let (id, text) = (id.to_owned(), text.to_owned());
    typed(
        self,
        Method::AgentsMatch,
        &proto::MatchParams {
            id,
            text,
            machine: None,
        },
    )
}

fn answer(&self, params: &proto::AnswerParams) -> Result<(), Error> {
    unit(self, Method::Answer, params)
}

fn emit(&self, params: &proto::EmitParams) -> Result<(), Error> {
    unit(self, Method::Emit, params)
}

fn exec(&self, params: &proto::ExecParams) -> Result<proto::ExecResult, Error> {
    typed(self, Method::Exec, params)
}

fn file_read(&self, params: &proto::FileParams) -> Result<Vec<u8>, Error> {
    typed(self, Method::FileRead, params)
}

fn file_write(&self, params: &proto::FileParams) -> Result<(), Error> {
    unit(self, Method::FileWrite, params)
}

fn flow_report(&self, params: &proto::ReportParams) -> Result<proto::Report, Error> {
    typed(self, Method::FlowReport, params)
}

fn get(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Get, &target(name))
}

fn handover(&self, params: &proto::HandoverParams) -> Result<proto::Handover, Error> {
    typed(self, Method::Handover, params)
}

fn handover_check(&self, params: &proto::HandoverCheckParams) -> Result<proto::Handover, Error> {
    typed(self, Method::HandoverCheck, params)
}

fn prompt(&self, name: &str, text: &str) -> Result<(), Error> {
    self.prompt_within(name, text, None)
}

fn prompt_within(&self, name: &str, text: &str, draft_wait: Option<u64>) -> Result<(), Error> {
    to_bridge(
        self,
        name,
        &proto::Input::Prompt(text.to_owned()),
        draft_wait,
    )
}

fn approve(&self, name: &str, option: &str, request: Option<&str>) -> Result<(), Error> {
    let (option, request) = (option.to_owned(), request.map(str::to_owned));
    to_bridge(self, name, &proto::Input::Approve { option, request }, None)
}

fn cancel(&self, name: &str) -> Result<(), Error> {
    to_bridge(self, name, &proto::Input::Cancel, None)
}

fn install_back(&self, params: &proto::Dest) -> Result<proto::Install, Error> {
    typed(self, Method::InstallBack, params)
}

fn install_find(&self, params: &proto::Source) -> Result<proto::Release, Error> {
    typed(self, Method::InstallFind, params)
}

fn install_ls(&self, params: &proto::Dest) -> Result<proto::Install, Error> {
    typed(self, Method::InstallLs, params)
}

fn install_stage(&self, params: &proto::Stage) -> Result<proto::Install, Error> {
    typed(self, Method::InstallStage, params)
}

fn install_swap(&self, params: &proto::Swap) -> Result<proto::Install, Error> {
    typed(self, Method::InstallSwap, params)
}

fn keys(&self, name: &str, keys: &[&str]) -> Result<(), Error> {
    let (name, keys) = (name.to_owned(), names(keys));
    unit(self, Method::Keys, &proto::KeysParams { name, keys })
}

fn kill(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Kill, &target(name))
}

fn label_set(&self, name: &str, labels: &[&str]) -> Result<proto::TerminalInfo, Error> {
    let (name, labels) = (name.to_owned(), names(labels));
    typed(
        self,
        Method::LabelSet,
        &proto::LabelSetParams { name, labels },
    )
}

fn ls(&self, params: &proto::LsParams) -> Result<Vec<proto::TerminalInfo>, Error> {
    typed(self, Method::Ls, params)
}

fn machine_add(&self, name: &str, target: &str) -> Result<(), Error> {
    let (name, target) = (name.to_owned(), target.to_owned());
    unit(
        self,
        Method::MachineAdd,
        &proto::MachineParams {
            name,
            target,
            ssh_config: None,
        },
    )
}

fn machines(&self) -> Result<Vec<proto::MachineInfo>, Error> {
    typed(self, Method::MachineLs, &serde_json::Map::new())
}

fn machine_rm(&self, name: &str) -> Result<(), Error> {
    unit(self, Method::MachineRm, &target(name))
}

fn stats(&self, params: &proto::StatsParams) -> Result<proto::MachineStats, Error> {
    typed(self, Method::MachineStats, params)
}

fn mcp_enable(&self, name: &str, enabled: bool) -> Result<proto::McpServerInfo, Error> {
    typed(
        self,
        Method::McpEnable,
        &proto::McpEnableParams {
            name: name.to_owned(),
            enabled,
        },
    )
}

fn mcp_list(&self) -> Result<Vec<proto::McpServerInfo>, Error> {
    typed(self, Method::McpList, &serde_json::json!({}))
}

fn mcp_remove(&self, name: &str) -> Result<(), Error> {
    unit(
        self,
        Method::McpRemove,
        &proto::McpRemoveParams {
            name: name.to_owned(),
        },
    )
}

fn mcp_set(&self, entry: &proto::McpServerEntry) -> Result<proto::McpServerInfo, Error> {
    typed(self, Method::McpSet, entry)
}

fn mode(&self, name: &str, mode: &str) -> Result<(), Error> {
    let (name, mode) = (name.to_owned(), mode.to_owned());
    unit(self, Method::Mode, &proto::ModeParams { name, mode })
}

fn model(&self, name: &str, model: &str) -> Result<(), Error> {
    let (name, model) = (name.to_owned(), model.to_owned());
    unit(self, Method::Model, &proto::ModelParams { name, model })
}

fn models(&self, params: &proto::ModelsParams) -> Result<Vec<proto::SeenModels>, Error> {
    typed(self, Method::ModelsLs, params)
}

fn proxy_keys(&self) -> Result<Vec<proto::ProxyKey>, Error> {
    typed(self, Method::ProxyKeys, &serde_json::json!({}))
}

fn proxy_revoke(&self, id: &str) -> Result<(), Error> {
    unit(
        self,
        Method::ProxyRevoke,
        &proto::KeyId { id: id.to_owned() },
    )
}

fn read(&self, params: &proto::ReadParams) -> Result<proto::ReadResult, Error> {
    typed(self, Method::Read, params)
}

fn screen(&self, name: &str) -> Result<String, Error> {
    let name = name.to_owned();
    let params = proto::ReadParams {
        name,
        ..proto::ReadParams::default()
    };
    Ok(self.read(&params)?.text)
}

fn resize(&self, name: &str, rows: u16, cols: u16) -> Result<(), Error> {
    let name = name.to_owned();
    unit(
        self,
        Method::Resize,
        &proto::ResizeParams { name, rows, cols },
    )
}

fn rm(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Rm, &target(name))
}

fn close(&self, name: &str) -> Result<(), Error> {
    for method in [Method::Kill, Method::Rm] {
        match unit(self, method, &target(name)) {
            Err(e) if e.code() == Some(proto::ErrorCode::NoSuchTerminal) => return Ok(()),
            done => done?,
        }
    }
    Ok(())
}

fn run(&self, params: &proto::RunParams) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Run, params)
}

fn secrets(&self) -> Result<Vec<proto::SavedSecret>, Error> {
    typed(self, Method::SecretLs, &serde_json::json!({}))
}

fn secret_rm(&self, scope: Option<&str>, name: &str) -> Result<(), Error> {
    unit(
        self,
        Method::SecretRm,
        &proto::SecretName {
            name: name.to_owned(),
            scope: scope.map(str::to_owned),
        },
    )
}

fn secret_set(&self, scope: Option<&str>, name: &str, value: String) -> Result<(), Error> {
    unit(
        self,
        Method::SecretSet,
        &proto::SecretSet {
            name: name.to_owned(),
            scope: scope.map(str::to_owned),
            value,
        },
    )
}

fn send(&self, params: &proto::SendParams) -> Result<(), Error> {
    unit(self, Method::Send, params)
}

fn sessions_ls(
    &self,
    params: &proto::SessionsLsParams,
) -> Result<Vec<proto::SessionRecord>, Error> {
    typed(self, Method::SessionsLs, params)
}

fn slot_limits(&self, limits: &proto::SlotLimits) -> Result<(), Error> {
    unit(self, Method::SlotLimits, limits)
}

fn slots(&self, machine: Option<&str>) -> Result<proto::Slots, Error> {
    let machine = machine.map(str::to_owned);
    typed(self, Method::SlotLs, &proto::SlotsParams { machine })
}

fn state(&self, name: &str, report: &proto::Reported) -> Result<proto::TerminalInfo, Error> {
    let (name, report) = (name.to_owned(), report.clone());
    typed(self, Method::State, &proto::StateParams { name, report })
}

fn procs(&self, name: &str) -> Result<Vec<proto::Proc>, Error> {
    typed(self, Method::TerminalProcs, &target(name))
}

fn tools_check(&self, params: &proto::CheckParams) -> Result<proto::CheckReply, Error> {
    typed(self, Method::ToolsCheck, params)
}

fn tools_proxy(&self, terminal: &str, server: &str) -> Result<proto::Server, Error> {
    let params = proto::ProxyParams {
        terminal: terminal.to_owned(),
        server: server.to_owned(),
    };
    typed(self, Method::ToolsProxy, &params)
}

fn upload(&self, params: &proto::UploadParams) -> Result<proto::Upload, Error> {
    typed(self, Method::Upload, params)
}

fn wait(&self, params: &proto::WaitParams) -> Result<proto::WaitResult, Error> {
    typed(self, Method::Wait, params)
}

fn wait_state(&self, name: &str, until: &[&str], secs: f64) -> Result<proto::WaitResult, Error> {
    let (name, until) = (name.to_owned(), names(until));
    let timeout = Some(secs);
    self.wait(&proto::WaitParams {
        name,
        until,
        timeout,
        ..proto::WaitParams::default()
    })
}

fn wait_output(&self, name: &str, pattern: &str, secs: f64) -> Result<proto::WaitResult, Error> {
    let (name, output) = (name.to_owned(), Some(pattern.to_owned()));
    let timeout = Some(secs);
    self.wait(&proto::WaitParams {
        name,
        output,
        timeout,
        ..proto::WaitParams::default()
    })
}

fn ready(&self, name: &str, secs: f64) -> Result<proto::AcpSession, Error> {
    let done = self.wait_output(name, "ACP session ready", secs)?;
    let outcome = done.outcome;
    let why = || Error::Bad(format!("{name}: no ACP session ({outcome:?})"));
    done.terminal.session.ok_or_else(why)
}
}
