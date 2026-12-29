use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value};
use shed_core::{b64, clock, rfc3339};
use shed_proto::Provider as ProviderRecord;

use crate::error::CloudError;
use crate::provider::{Provider, SpawnSpec};
use crate::shared::COPIES;
use crate::workspace::{VM_MARK, path_str, quote};

/// What the agent on a VM is started with.
#[derive(Clone, Debug)]
pub struct BridgeConfig {
    pub machine_id: String,
    /// The folder on the VM the agent starts in.
    pub workdir: PathBuf,
    /// The loopback port on the VM that reaches the token proxy.
    pub port: u16,
    pub proxy_secret: String,
    pub provider: ProviderRecord,
    pub remote_cmd: Vec<String>,
    /// The variables of the run's model and effort: the only ones of the host's side that reach the VM.
    pub picks: Vec<(String, String)>,
}

const RUN: &str = "#shed:run";
const NO_PROGRAM: i32 = 44;
const LOGIN_PATH: &str = "SHED_VM_PATH=\"$(bash -lc 'printf \"\\n%s\" \"$PATH\"' </dev/null 2>/dev/null | tail -n 1)\"\n\
    export PATH=\"${SHED_VM_PATH:+$SHED_VM_PATH:}$PATH\"\n\
    unset SHED_VM_PATH\n";

/// The command that runs the VM's ACP agent on its stdio, and the text its input takes first: it holds the proxy key, which no argument may.
pub fn agent_command<P: Provider + ?Sized>(
    provider: &P,
    cfg: &BridgeConfig,
) -> Result<(SpawnSpec, String), CloudError> {
    let read = format!(
        "exec bash -c 's=\nwhile IFS= read -r l || exit 1; [ \"$l\" != \"{RUN}\" ]; do s=\"$s$l\n\"; done; eval \"$s\"'"
    );
    let first = format!("{}{RUN}\n", render_remote_script(cfg)?);
    Ok((provider.ssh_command(&cfg.machine_id, &read)?, first))
}

/// Fails with the program's name when VM `id` has no `program` in `workdir` or on a login shell's `PATH`.
pub fn find_program<P: Provider + ?Sized>(
    provider: &P,
    id: &str,
    (program, workdir): (&str, &Path),
    timeout: Duration,
) -> Result<(), CloudError> {
    let (at, named) = (quote(path_str(workdir)?), quote(program));
    let script = format!(
        "{LOGIN_PATH}mkdir -p {at} && cd {at} || exit 1\ncommand -v -- {named} >/dev/null || exit {NO_PROGRAM}"
    );
    match provider.exec(id, &script, timeout)? {
        (NO_PROGRAM, _) => Err(CloudError::NoProgram(program.to_owned())),
        _ => Ok(()),
    }
}

/// A script for the VM that succeeds once an HTTP server answers through its end of the tunnel.
#[must_use]
pub fn probe_script(port: u16) -> String {
    format!(
        "exec 3<>/dev/tcp/127.0.0.1/{port} || exit 1\n\
         printf 'GET / HTTP/1.1\\r\\nhost: localhost\\r\\n\\r\\n' >&3\n\
         IFS= read -r -t 10 line <&3 || exit 1\n\
         case \"$line\" in HTTP/*) ;; *) exit 1 ;; esac"
    )
}

/// Returns optional ACP `authenticate(methodId, _meta)` parameters required right after `initialize`.
#[must_use]
pub fn acp_authenticate(cfg: &BridgeConfig) -> Option<(String, Option<Map<String, Value>>)> {
    let vm = cfg.provider.proxy.as_ref()?.vm.as_ref()?;
    let method = vm.acp_auth_method.clone()?;
    let meta = vm.acp_auth_meta.as_deref().and_then(|tpl| {
        let expanded = expand_vars(tpl, cfg, "");
        serde_json::from_str::<Value>(&expanded)
            .ok()
            .and_then(|v| v.as_object().cloned())
    });
    Some((method, meta))
}

/// Renders the remote bash script that writes the agent's proxy config, in a folder every start shares, and execs it.
pub fn render_remote_script(cfg: &BridgeConfig) -> Result<String, CloudError> {
    let proxy = cfg
        .provider
        .proxy
        .as_ref()
        .ok_or_else(|| CloudError::Other("provider has no [proxy] configuration".to_owned()))?;
    let cmd = if !cfg.remote_cmd.is_empty() {
        &cfg.remote_cmd
    } else if let Some(vm_cmd) = proxy.vm.as_ref().map(|v| &v.cmd).filter(|c| !c.is_empty()) {
        vm_cmd
    } else {
        return Err(CloudError::Other(
            "no remote ACP agent command configured".to_owned(),
        ));
    };
    let workdir = quote(path_str(&cfg.workdir)?);
    let mut s = String::from(
        "set -eu\n\
         umask 077\n\
         SHED_VM_CFG=\"$HOME/.shed-agent\"\n\
         mkdir -p \"$SHED_VM_CFG\"\n",
    );
    s.push_str(LOGIN_PATH);
    writeln!(s, "export {VM_MARK}=\"$HOME\"").ok();
    writeln!(
        s,
        "[ ! -d \"$HOME/{COPIES}\" ] || export CARGO_NET_GIT_FETCH_WITH_CLI=true"
    )
    .ok();
    if !proxy.base_url_var.is_empty() {
        writeln!(
            s,
            "export {}=http://127.0.0.1:{}",
            proxy.base_url_var, cfg.port
        )
        .ok();
    }
    if !proxy.key_var.is_empty() {
        writeln!(s, "export {}={}", proxy.key_var, quote(&cfg.proxy_secret)).ok();
    }
    if let Some(dir_var) = cfg.provider.config_dir_var.as_deref()
        && !dir_var.is_empty()
    {
        writeln!(s, "export {dir_var}=\"$SHED_VM_CFG\"").ok();
    }
    let jwt = b64::dummy_jwt(&cfg.proxy_secret);
    if let Some(vm) = &proxy.vm {
        write_vm_files(&mut s, &vm.files, cfg, &jwt);
        for (k, v) in &vm.env {
            let expanded = expand_vars(v, cfg, &jwt);
            writeln!(s, "export {k}={}", quote_in_vm(&expanded)).ok();
        }
    }
    for (k, v) in &cfg.picks {
        writeln!(s, "export {k}={}", quote(v)).ok();
    }
    writeln!(s, "mkdir -p {workdir} && cd {workdir}").ok();
    s.push_str("exec");
    for arg in cmd {
        s.push(' ');
        s.push_str(&quote(arg));
    }
    s.push('\n');
    Ok(s)
}

fn quote_in_vm(text: &str) -> String {
    quote(text).replace("{config_dir}", "'\"$SHED_VM_CFG\"'")
}

fn write_vm_files(s: &mut String, files: &BTreeMap<String, String>, cfg: &BridgeConfig, jwt: &str) {
    for (rel, tpl) in files {
        let content = expand_vars(tpl, cfg, jwt);
        let qrel = quote(rel);
        let qcontent = quote_in_vm(&content);
        writeln!(
            s,
            "mkdir -p \"$(dirname \"$SHED_VM_CFG/\"{qrel})\"\n\
             printf '%s' {qcontent} > \"$SHED_VM_CFG/\"{qrel}\n\
             chmod 600 \"$SHED_VM_CFG/\"{qrel}"
        )
        .ok();
    }
}

fn expand_vars(tpl: &str, cfg: &BridgeConfig, jwt: &str) -> String {
    let port = cfg.port.to_string();
    let now_rfc3339 = rfc3339::utc(clock::unix_now());
    tpl.replace("{port}", &port)
        .replace("{key}", &cfg.proxy_secret)
        .replace("{jwt}", jwt)
        .replace("{now_rfc3339}", &now_rfc3339)
}
