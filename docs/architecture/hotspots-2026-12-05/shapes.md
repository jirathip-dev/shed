# Shapes: file maps, signatures and who may call whom (#646)

For [adr.md](adr.md). No type, field, method, variant or wire name changes, so there is no schema here: the
shapes are where the code lives and what the new private functions take and return. The file maps of the ten
files in open PRs are [those of #491](../hotspots-2026-11-30/shapes.md).

## `crates/shed-proto/src/machine/`

`machine.rs` (274 lines) becomes a folder. Each type moves whole, with its doc lines and derives, as it stands.

| file | holds | lines |
|---|---|---|
| `mod.rs` | the module's doc line; a `mod` and a `pub use …::*` line per file | about 12 |
| `exec.rs` | `REPLY_LIMIT`, `ExecParams`, `ExecResult`, `FileParams` | about 70 |
| `stats.rs` | `StatsParams`, `Proc`, `Sample`, `MemLevel`, `MachineStats` | about 120 |
| `link.rs` | `MachineParams`, `LinkState`, `Link` | about 65 |
| `doctor.rs` | `DoctorParams`, `CheckStatus`, `DoctorCheck` | about 45 |

`crates/shed-proto/src/lib.rs` keeps its two lines (`pub mod machine;` and `pub use machine::*;`) and is not
edited. Every path that compiles today compiles after: `shed_proto::Link` and `shed_proto::machine::Link`.

`Link` and `Sample` stay the two structs where features meet: a link fact and a health measure are a field
each. That is why `link.rs` and `stats.rs` are `shared` under a limit, as `accounts/account.rs` and
`terminal/info.rs` are since slice 7.

## `crates/shed-server/src/serve.rs`

One file, as today. `listen` (96 lines) becomes five private functions and a body that calls them in order.
Nothing else in the file moves: `watch`, `kill`, `sample`, `record_stats`, `serve`, `stop_signals`, `bind`,
`accept` and `raise_open_files` stay as they are, as do the two public names (`serve`, `Doctor`).

```rust
fn load(paths: &Paths, masters: Vec<OwnedFd>, again: handover::Restart, doctor: Doctor)
    -> io::Result<(Shared, UnboundedReceiver<()>)>;

async fn start(registry: &Shared, paths: &Paths, sample_every: Duration) -> io::Result<Arc<Links>>;

fn open(paths: &Paths, inherited: Option<std::os::unix::net::UnixListener>, early: Vec<UnixStream>,
    registry: &Shared, links: &Arc<Links>) -> io::Result<tokio::net::UnixListener>;

async fn serving(listener: &tokio::net::UnixListener, registry: &Shared, links: &Arc<Links>,
    stop: impl Future<Output = ()>, handovers: &mut UnboundedReceiver<()>);

async fn drain(registry: &Shared);
```

Which of today's statements go where, in today's order:

| step | statements of today's `listen` |
|---|---|
| `load` | `Registry::load`; the providers folder, the doctor checks and the restart control set on it; the registry shared; `watch` for each running terminal |
| `start` | `keep_saved`; `sample`; the first `record_stats` and its loop; the control folder; `Links::new`; `accounts::noted` then `accounts::beat`; `links.sync`; `flows::run`; `proxy::start` on its bound socket; `inside::listen`, whose failure is printed and not fatal |
| `open` | the inherited listener or a new `bind`; the queued connections made async; the ready line; a `connection` per queued one |
| `serving` | the `select!` loop: accept, stop, a handover that came back |
| `drain` | `close` and its save; `release_lanes`; the kill of each terminal left |

## `crates/shed-server/src/registry/`

`Registry::load` (103 lines) becomes the body in [README.md](README.md#how-it-reads-afterwards). Its signature
does not change, so its 17 callers (`serve.rs` and 16 in tests) are not edited.

```rust
impl Registry {
    fn new(path: &Path, socket: &Path) -> Self;
}

#[derive(Default)]
pub(crate) struct Saver { … }

fn read(path: &Path) -> io::Result<StateFile>;

struct Revive<'a> {
    state: &'a Path,
    shell: String,
    now: u64,
}

impl Revive<'_> {
    fn new(state: &Path) -> Revive<'_>;
    fn entry(&self, saved: Saved, adopted: Option<Terminal>, events: &mut Events) -> Entry;
}

fn drop_stray_histories(state: &Path, entries: &BTreeMap<String, Entry>);
```

| item | file | what it is |
|---|---|---|
| `Registry::new` | `registry/mod.rs`, under the struct | a registry at these paths with no terminals: every field's start value, the kept stats read from their file. The only place that names every field |
| `Saver`'s `Default` | `registry/save.rs` | the six start values `load` spells out today |
| `read` | `registry/load.rs` | the state file, or an empty one when there is none |
| `Revive::entry` | `registry/load.rs` | one saved terminal to its `Entry`, by the second statechart in the README; it emits `started` for a respawned one |
| `drop_stray_histories` | `registry/load.rs` | deletes the history file of a name that is no longer a terminal |

`serve.rs` goes on setting `providers`, `doctor` and `control` on the loaded registry, in its `load`.

## Who may call whom

No crate is added and no `[[layer]]` changes. What holds each rule is the compiler, through privacy.

| item | may be called by | held by |
|---|---|---|
| `serve.rs`: `load`, `start`, `open`, `serving`, `drain` | `listen` only | private to the file |
| `Registry::new` | `Registry::load` only | private to `registry` |
| `read`, `Revive`, `drop_stray_histories` | `Registry::load` only | private to `registry/load.rs` |
| `Registry::load` | `serve.rs` and tests, as today | unchanged |
| a file of `shed-proto/src/machine/` | anyone, through `shed_proto::` | unchanged; no file of the folder needs another one today |

A background service keeps its code in its own module (`accounts`, `flows`, `proxy`, `inside`, `links`,
`registry`) and gives `start` one function to call. `start` holds only those calls.
