mod agent;
mod forward;
mod vm;

use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use shed_host::runner::{Run, Woke};

use super::appended;
pub use forward::signal;

/// The file name the tests' hosts run it as.
pub const PROVIDER: &str = "fake-provider";

const NAP: Duration = Duration::from_millis(5);

struct Exit(i32, String);

type Go<T> = Result<T, Exit>;

fn exit<T>(code: i32) -> Go<T> {
    Err(Exit(code, String::new()))
}

fn says<T>(why: &str) -> Go<T> {
    Err(Exit(1, why.to_owned()))
}

impl From<std::io::Error> for Exit {
    fn from(e: std::io::Error) -> Self {
        Self(1, e.to_string())
    }
}

fn var(name: &str) -> Option<String> {
    super::var(name).filter(|v| !v.is_empty())
}

fn is_on(name: &str) -> bool {
    var(name).as_deref() == Some("1")
}

fn until(run: &Run, mut done: impl FnMut() -> bool) -> Go<()> {
    while !done() {
        if run.wait(None, NAP) == Woke::End {
            return exit(1);
        }
    }
    Ok(())
}

fn state(root: &Path) -> Value {
    let kept = fs::read(root.join("state.json")).ok();
    let none = || json!({"next": 0, "vms": {}, "deleted": []});
    kept.map_or_else(none, |k| serde_json::from_slice(&k).expect("the state"))
}

fn change(root: &Path, change: impl FnOnce(&mut Value) -> Go<()>) -> Go<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut state, new) = (state(root), root.join("state.json.new"));
    change(&mut state)?;
    fs::write(&new, state.to_string())?;
    Ok(fs::rename(new, root.join("state.json"))?)
}

struct Call<'a> {
    run: &'a Run,
    root: PathBuf,
    args: Vec<String>,
}

/// Runs it, as a [`shed_host::runner::Stand`].
pub fn provider(run: &Run) -> i32 {
    let root = PathBuf::from(var("FAKE_CLOUD_ROOT").expect("the provider's folder"));
    let words = [&[PROVIDER.to_owned()], &run.args[..]].concat();
    appended(&root.join("argv.log"), &json!(words).to_string());
    let args = run.args.iter().filter(|a| *a != "--json");
    let args: Vec<String> = args.cloned().collect();
    let name = args.first().cloned().unwrap_or_default();
    let answers = root.join("answered.log");
    let call = Call { run, root, args };
    let (code, answer) = match call.answers(&name) {
        Ok(answer) => (0, answer),
        Err(Refused(Exit(code, why), answer)) => {
            if !why.is_empty() {
                super::complains(run, &why);
            }
            (code, answer)
        }
    };
    if !["forward", "ssh"].contains(&name.as_str()) {
        appended(&answers, &name);
    }
    if !answer.is_null() {
        super::says(&run.line, &format!("{answer}\n"));
    }
    code
}

struct Refused(Exit, Value);

impl<E: Into<Exit>> From<E> for Refused {
    fn from(e: E) -> Self {
        Self(e.into(), Value::Null)
    }
}

fn refused<T>(code: &str, error: &str) -> Result<T, Refused> {
    let answer = json!({"code": code, "error": error});
    Err(Refused(Exit(1, String::new()), answer))
}

impl Call<'_> {
    fn flag(&self, name: &str) -> Option<&str> {
        let at = self.args.iter().position(|a| a == name)?;
        Some(&self.args[at + 1])
    }

    fn gate(&self, var_name: &str) -> Go<()> {
        let Some(gate) = var(var_name) else {
            return Ok(());
        };
        fs::write(format!("{gate}.asked"), "")?;
        until(self.run, || Path::new(&gate).exists())
    }

    fn vm(&self, id: &str) -> Option<vm::Vm> {
        state(&self.root)["vms"].get(id).map(vm::Vm::of)
    }

    fn home(&self, id: &str) -> Option<PathBuf> {
        self.vm(id).map(|vm| vm.home)
    }

    fn answers(&self, name: &str) -> Result<Value, Refused> {
        let id = self.args.get(1).map_or("", String::as_str);
        match name {
            "new" => self.new_vm(),
            "info" if self.home(id).is_some() => Ok(json!({"id": id})),
            "info" => refused("not_found", "no such vm"),
            "list" => {
                let label = self.flag("--label");
                let state = state(&self.root);
                let all = state["vms"].as_object().expect("the machines").values();
                let all = all.filter(|v| label.is_none_or(|l| v["label"] == *l));
                let all: Vec<Value> = all.map(|v| json!({"id": v["id"]})).collect();
                Ok(json!({"sandboxes": all, "pageInfo": {"hasMore": false}}))
            }
            "delete" => {
                self.gate("FAKE_CLOUD_DELETE_GATE")?;
                change(&self.root, |state| {
                    let vms = state["vms"].as_object_mut().expect("the machines");
                    vms.remove(id);
                    let deleted = state["deleted"].as_array_mut().expect("the deleted");
                    deleted.push(id.into());
                    Ok(())
                })?;
                Ok(json!({"deleted": true}))
            }
            "exec" => self.exec(id),
            "scp" => {
                let path = |spec: &str| match spec.split_once(':') {
                    Some((id, rel)) => self.home(id).map(|home| home.join(rel)),
                    None => Some(spec.into()),
                };
                let (from, to) = (path(id), path(&self.args[2]));
                let (Some(from), Some(to)) = (from, to) else {
                    return Err(Exit(1, "no such vm".to_owned()).into());
                };
                fs::write(to, fs::read(from)?)?;
                Ok(json!({"ok": true}))
            }
            "forward" => Ok(forward::holds(self, id).map(|()| Value::Null)?),
            "ssh" => Ok(self.ssh(id).map(|()| Value::Null)?),
            _ => Ok(exit(2)?),
        }
    }

    fn new_vm(&self) -> Result<Value, Refused> {
        if is_on("FAKE_CLOUD_FAIL_NEW") {
            return refused("limit_reached", "simulated start failure");
        }
        self.gate("FAKE_CLOUD_GATE")?;
        let label = self.flag("--label").unwrap_or_default();
        let mut made = String::new();
        change(&self.root, |state| {
            let n = state["next"].as_u64().unwrap_or(0) + 1;
            state["next"] = n.into();
            made = format!("fake-vm-{n}");
            let programs = self.root.join(format!("{made}.programs"));
            let home = self.root.join(&made);
            vm::made(&home, &programs)?;
            state["vms"][&made] =
                json!({"id": made, "label": label, "home": home, "programs": programs});
            Ok(())
        })?;
        Ok(json!({"id": made}))
    }

    fn exec(&self, id: &str) -> Result<Value, Refused> {
        until(self.run, || !self.root.join("slow").exists())?;
        if self.root.join("offline").exists() {
            return refused("network", "no answer from vm.example as someone");
        }
        let Some(vm) = self.vm(id) else {
            return refused("not_found", "gone");
        };
        let script = self.args.last().expect("a script");
        let (code, said) = vm::runs(self.run, &vm, script)?;
        Ok(json!({"exitCode": code, "stdout": said}))
    }

    fn ssh(&self, id: &str) -> Go<()> {
        const RUN: &str = "#shed:run\n";
        let Some(vm) = self.vm(id) else {
            return exit(1);
        };
        let mut input = BufReader::new(self.run.line.try_clone()?);
        let mut script = String::new();
        while !script.ends_with(RUN) {
            if input.read_line(&mut script)? == 0 {
                return exit(1);
            }
        }
        let reads = self.args.last().expect("what reads it");
        let (args, vars) = vm::starts(self.run, &vm, (reads, &script))?;
        agent::Agent::new(self.run, input, &args, vars).serves()
    }
}
