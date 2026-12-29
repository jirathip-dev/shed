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

const HOLDERS: &str = r#"export LC_ALL=C PATH="$PATH:/usr/sbin:/sbin"
if sudo -n true 2>/dev/null; then as_root() { sudo -n "$@"; }; else as_root() { "$@"; }; fi
holders() {
  if command -v ss >/dev/null; then
    as_root ss -Hltnp "sport = :$PORT"
  else
    as_root lsof -nP -F pn "-iTCP:$PORT" -sTCP:LISTEN
  fi 2>/dev/null | PORT=$PORT awk '
    /^p[0-9]+$/ { process = substr($0, 2); next }
    {
      at = ""
      for (i = 1; i <= NF && at == ""; i++) if ($i ~ (":" ENVIRON["PORT"] "$")) at = $i
      sub(/^n/, "", at); sub(/:[0-9]+$/, "", at); sub(/%.*/, "", at); gsub(/\[|\]/, "", at)
      if (at !~ /^(127\.0\.0\.1|::ffff:127\.0\.0\.1|0\.0\.0\.0|::|\*)$/) next
      pid = process
      for (rest = $0; match(rest, /pid=[0-9]+/); rest = substr(rest, RSTART + RLENGTH)) {
        found = substr(rest, RSTART + 4, RLENGTH - 4)
        if (pid != "" && pid != found) unsure = 1
        pid = found
      }
      if (pid == "" || (held != "" && pid != held)) unsure = 1
      held = pid
    }
    END {
      if (unsure) print "-"
      else if (held != "") print held
    }'
}
born() {
  if stat=$(as_root cat "/proc/$1/stat" 2>/dev/null); then
    echo "${stat##*) }" | cut -d' ' -f20
  else
    echo $(as_root ps -o lstart= -p "$1") | tr ' ' _
  fi
}
"#;
const END: &str = "shed-tunnel-end ";
const FREE_PORT: &str = r#"held=$(holders)
[ -n "$held" ] || exit 0
[ "$held" != - ] || exit 1
table=$(as_root ps axeww -o pid= -o ppid= -o command=) || exit 1
ends=$(printf '%s\n' "$table" | HELD=$(echo $held) MARK=" $VM_MARK=" SELF=$$ awk '
  { up[$1] = $2 }
  index($0, ENVIRON["MARK"]) { agent[$1] }
  END {
    do {
      more = 0
      for (pid in up) if (!(pid in agent) && up[pid] in agent) { agent[pid]; more = 1 }
    } while (more)
    agent[ENVIRON["SELF"]]
    for (pid in agent) for (at = pid; at in up && !(at in spared); at = up[at]) spared[at]
    n = split(ENVIRON["HELD"], held, " ")
    for (i = 1; i <= n; i++) if (!(held[i] in spared)) print held[i]
  }')
ends=$(for pid in $ends; do
  case " $OURS " in (*" $pid:$(born "$pid") "*) echo "$pid" ;; esac
done)
[ -n "$ends" ] || exit 1
as_root kill -KILL $ends 2>/dev/null
for _ in 1 2 3 4 5; do
  [ -n "$(holders)" ] || exit 0
  sleep 0.2
done
exit 1"#;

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

/// A script for the VM that succeeds once the token proxy, known by the words `answer`, answers through the VM's end of the tunnel; [`tunnel_ends`] reads from its output what listens there. It names nothing when several listeners could have answered, or when what listens changed around the answer.
#[must_use]
pub fn probe_script(port: u16, answer: &str) -> String {
    let answer = quote(answer);
    format!(
        "PORT={port}\n{HOLDERS}\
         ends() {{ for pid in $(holders); do [ \"$pid\" = - ] || echo \"{END}$pid:$(born \"$pid\")\"; done; }}\n\
         held=$(ends)\n\
         exec 3<>/dev/tcp/127.0.0.1/{port} || exit 1\n\
         printf 'GET / HTTP/1.1\\r\\nhost: localhost\\r\\n\\r\\n' >&3\n\
         said=\n\
         while IFS= read -r -t 10 line <&3 || [ -n \"$line\" ]; do\n\
         case \"$line\" in *{answer}*) said=1; break ;; esac\n\
         done\n\
         [ -n \"$said\" ] || exit 1\n\
         [ \"$held\" != \"$(ends)\" ] || printf '%s\\n' \"$held\"\n\
         exit 0"
    )
}

/// The processes that held the VM's end of the tunnel when a [`probe_script`] that passed `said` this, each with its start time.
#[must_use]
pub fn tunnel_ends(said: &str) -> Vec<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_:".contains(c);
    let whole = |end: &&str| {
        let born = end.split_once(':').map_or("", |(_, born)| born);
        !born.is_empty() && end.chars().all(plain)
    };
    let ends = said.lines().filter_map(|l| l.trim_end().strip_prefix(END));
    ends.filter(whole).map(str::to_owned).collect()
}

/// A script for the VM that ends what takes the connections to `127.0.0.1:port` there if it is one of `ends`, which [`tunnel_ends`] gave, and never the agent, its children or what they run under; it fails while the port stays taken.
#[must_use]
pub fn free_port_script(port: u16, ends: &[String]) -> String {
    let ours = quote(&ends.join(" "));
    format!("PORT={port} VM_MARK={VM_MARK} OURS={ours}\n{HOLDERS}{FREE_PORT}")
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
