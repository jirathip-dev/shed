/// The methods, with their parameter and result types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    #[doc = "`account.add`: `AccountAdd` → `Account`."]
    AccountAdd,
    #[doc = "`account.answer`: `AccountAnswer` → `Empty`."]
    AccountAnswer,
    #[doc = "`account.login`: `AccountLogin` → `Login`."]
    AccountLogin,
    #[doc = "`account.ls`: `AccountsParams` → `Vec<Account>`."]
    AccountLs,
    #[doc = "`account.rm`: `AccountName` → `Empty`."]
    AccountRm,
    #[doc = "`account.set`: `AccountSet` → `Account`."]
    AccountSet,
    #[doc = "`account.status`: `AccountName` → `Account`."]
    AccountStatus,
    #[doc = "`account.usage`: `UsageParams` → `Vec<UsageDay>`."]
    AccountUsage,
    #[doc = "`account.use`: `AccountUse` → `AccountMoves`."]
    AccountUse,
    #[doc = "`acp.answer`: `AnswerParams` → `Empty`."]
    Answer,
    #[doc = "`acp.mode`: `ModeParams` → `Empty`."]
    Mode,
    #[doc = "`acp.model`: `ModelParams` → `Empty`."]
    Model,
    #[doc = "`acp.set`: `SetParams` → `Applied`."]
    Set,
    #[doc = "`agents`: `AgentsParams` → `Vec<AgentInfo>`."]
    Agents,
    #[doc = "`agents.install`: `AgentsInstall` → `TerminalInfo`."]
    AgentsInstall,
    #[doc = "`agents.match`: `MatchParams` → `Matched`."]
    AgentsMatch,
    #[doc = "`attach`: `Target` → `TerminalInfo`."]
    Attach,
    #[doc = "`changes`: `Empty` → `Empty`."]
    Changes,
    #[doc = "`code.find`: `FindParams` → `FindResult`."]
    CodeFind,
    #[doc = "`code.grep`: `GrepParams` → `GrepResult`."]
    CodeGrep,
    #[doc = "`code.outline`: `OutlineParams` → `OutlineResult`."]
    CodeOutline,
    #[doc = "`doctor`: `DoctorParams` → `Vec<DoctorCheck>`."]
    Doctor,
    #[doc = "`emit`: `EmitParams` → `Empty`."]
    Emit,
    #[doc = "`events`: `EventsParams` → `Empty`."]
    Events,
    #[doc = "`exec`: `ExecParams` → `ExecResult`."]
    Exec,
    #[doc = "`file.read`: `FileParams` → `Vec<u8>`."]
    FileRead,
    #[doc = "`file.write`: `FileParams` → `Empty`."]
    FileWrite,
    #[doc = "`flow.report`: `ReportParams` → `Report`."]
    FlowReport,
    #[doc = "`get`: `Target` → `TerminalInfo`."]
    Get,
    #[doc = "`handover`: `HandoverParams` → `Handover`."]
    Handover,
    #[doc = "`handover.check`: `HandoverCheckParams` → `Handover`."]
    HandoverCheck,
    #[doc = "`heartbeat`: `Empty` → `Empty`."]
    Heartbeat,
    #[doc = "`hello`: `Hello` → `Hello`."]
    Hello,
    #[doc = "`install.back`: `Dest` → `Install`."]
    InstallBack,
    #[doc = "`install.find`: `Source` → `Release`."]
    InstallFind,
    #[doc = "`install.ls`: `Dest` → `Install`."]
    InstallLs,
    #[doc = "`install.stage`: `Stage` → `Install`."]
    InstallStage,
    #[doc = "`install.swap`: `Swap` → `Install`."]
    InstallSwap,
    #[doc = "`keys`: `KeysParams` → `Empty`."]
    Keys,
    #[doc = "`kill`: `Target` → `TerminalInfo`."]
    Kill,
    #[doc = "`label.set`: `LabelSetParams` → `TerminalInfo`."]
    LabelSet,
    #[doc = "`ls`: `LsParams` → `Vec<TerminalInfo>`."]
    Ls,
    #[doc = "`machine.add`: `MachineParams` → `Empty`."]
    MachineAdd,
    #[doc = "`machine.ls`: `Empty` → `Vec<MachineInfo>`."]
    MachineLs,
    #[doc = "`machine.rm`: `Target` → `Empty`."]
    MachineRm,
    #[doc = "`machine.stats`: `StatsParams` → `MachineStats`."]
    MachineStats,
    #[doc = "`mcp.enable`: `McpEnableParams` → `McpServerInfo`."]
    McpEnable,
    #[doc = "`mcp.list`: `Empty` → `Vec<McpServerInfo>`."]
    McpList,
    #[doc = "`mcp.remove`: `McpRemoveParams` → `Empty`."]
    McpRemove,
    #[doc = "`mcp.set`: `McpServerEntry` → `McpServerInfo`."]
    McpSet,
    #[doc = "`models.ls`: `ModelsParams` → `Vec<SeenModels>`."]
    ModelsLs,
    #[doc = "`proxy.keys`: `Empty` → `Vec<ProxyKey>`."]
    ProxyKeys,
    #[doc = "`proxy.relay`: `Empty` → `Relay`."]
    ProxyRelay,
    #[doc = "`proxy.revoke`: `KeyId` → `Empty`."]
    ProxyRevoke,
    #[doc = "`read`: `ReadParams` → `ReadResult`."]
    Read,
    #[doc = "`resize`: `ResizeParams` → `Empty`."]
    Resize,
    #[doc = "`rm`: `Target` → `TerminalInfo`."]
    Rm,
    #[doc = "`rpc.discover`: `Empty` → `Value`."]
    Discover,
    #[doc = "`run`: `RunParams` → `TerminalInfo`."]
    Run,
    #[doc = "`screen.watch`: `WatchParams` → `Empty`."]
    ScreenWatch,
    #[doc = "`script`: `ScriptParams` → `ScriptResult`."]
    Script,
    #[doc = "`secret.ls`: `Empty` → `Vec<SavedSecret>`."]
    SecretLs,
    #[doc = "`secret.rm`: `SecretName` → `Empty`."]
    SecretRm,
    #[doc = "`secret.set`: `SecretSet` → `Empty`."]
    SecretSet,
    #[doc = "`send`: `SendParams` → `Empty`."]
    Send,
    #[doc = "`sessions.ls`: `SessionsLsParams` → `Vec<SessionRecord>`."]
    SessionsLs,
    #[doc = "`slot.free`: `Empty` → `Empty`."]
    SlotFree,
    #[doc = "`slot.limits`: `SlotLimits` → `Empty`."]
    SlotLimits,
    #[doc = "`slot.ls`: `SlotsParams` → `Slots`."]
    SlotLs,
    #[doc = "`slot.take`: `Slot` → `Taken`."]
    SlotTake,
    #[doc = "`state`: `StateParams` → `TerminalInfo`."]
    State,
    #[doc = "`terminal.input`: `SendParams` → `Empty`."]
    Input,
    #[doc = "`terminal.keys`: `KeysParams` → `Empty`."]
    TerminalKeys,
    #[doc = "`terminal.procs`: `Target` → `Vec<Proc>`."]
    TerminalProcs,
    #[doc = "`terminal.readonly`: `TerminalParams` → `Empty`."]
    ReadOnly,
    #[doc = "`terminal.resize`: `TerminalResizeParams` → `Empty`."]
    TerminalResize,
    #[doc = "`tools.check`: `CheckParams` → `CheckReply`."]
    ToolsCheck,
    #[doc = "`tools.proxy`: `ProxyParams` → `Server`."]
    ToolsProxy,
    #[doc = "`upload`: `UploadParams` → `Upload`."]
    Upload,
    #[doc = "`wait`: `WaitParams` → `WaitResult`."]
    Wait,
}

impl Method {
    /// Every method, in wire-name order.
    pub const ALL: [Self; 80] = [Self::AccountAdd, Self::AccountAnswer, Self::AccountLogin, Self::AccountLs, Self::AccountRm, Self::AccountSet, Self::AccountStatus, Self::AccountUsage, Self::AccountUse, Self::Answer, Self::Mode, Self::Model, Self::Set, Self::Agents, Self::AgentsInstall, Self::AgentsMatch, Self::Attach, Self::Changes, Self::CodeFind, Self::CodeGrep, Self::CodeOutline, Self::Doctor, Self::Emit, Self::Events, Self::Exec, Self::FileRead, Self::FileWrite, Self::FlowReport, Self::Get, Self::Handover, Self::HandoverCheck, Self::Heartbeat, Self::Hello, Self::InstallBack, Self::InstallFind, Self::InstallLs, Self::InstallStage, Self::InstallSwap, Self::Keys, Self::Kill, Self::LabelSet, Self::Ls, Self::MachineAdd, Self::MachineLs, Self::MachineRm, Self::MachineStats, Self::McpEnable, Self::McpList, Self::McpRemove, Self::McpSet, Self::ModelsLs, Self::ProxyKeys, Self::ProxyRelay, Self::ProxyRevoke, Self::Read, Self::Resize, Self::Rm, Self::Discover, Self::Run, Self::ScreenWatch, Self::Script, Self::SecretLs, Self::SecretRm, Self::SecretSet, Self::Send, Self::SessionsLs, Self::SlotFree, Self::SlotLimits, Self::SlotLs, Self::SlotTake, Self::State, Self::Input, Self::TerminalKeys, Self::TerminalProcs, Self::ReadOnly, Self::TerminalResize, Self::ToolsCheck, Self::ToolsProxy, Self::Upload, Self::Wait];

    /// The wire name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AccountAdd => "account.add",
            Self::AccountAnswer => "account.answer",
            Self::AccountLogin => "account.login",
            Self::AccountLs => "account.ls",
            Self::AccountRm => "account.rm",
            Self::AccountSet => "account.set",
            Self::AccountStatus => "account.status",
            Self::AccountUsage => "account.usage",
            Self::AccountUse => "account.use",
            Self::Answer => "acp.answer",
            Self::Mode => "acp.mode",
            Self::Model => "acp.model",
            Self::Set => "acp.set",
            Self::Agents => "agents",
            Self::AgentsInstall => "agents.install",
            Self::AgentsMatch => "agents.match",
            Self::Attach => "attach",
            Self::Changes => "changes",
            Self::CodeFind => "code.find",
            Self::CodeGrep => "code.grep",
            Self::CodeOutline => "code.outline",
            Self::Doctor => "doctor",
            Self::Emit => "emit",
            Self::Events => "events",
            Self::Exec => "exec",
            Self::FileRead => "file.read",
            Self::FileWrite => "file.write",
            Self::FlowReport => "flow.report",
            Self::Get => "get",
            Self::Handover => "handover",
            Self::HandoverCheck => "handover.check",
            Self::Heartbeat => "heartbeat",
            Self::Hello => "hello",
            Self::InstallBack => "install.back",
            Self::InstallFind => "install.find",
            Self::InstallLs => "install.ls",
            Self::InstallStage => "install.stage",
            Self::InstallSwap => "install.swap",
            Self::Keys => "keys",
            Self::Kill => "kill",
            Self::LabelSet => "label.set",
            Self::Ls => "ls",
            Self::MachineAdd => "machine.add",
            Self::MachineLs => "machine.ls",
            Self::MachineRm => "machine.rm",
            Self::MachineStats => "machine.stats",
            Self::McpEnable => "mcp.enable",
            Self::McpList => "mcp.list",
            Self::McpRemove => "mcp.remove",
            Self::McpSet => "mcp.set",
            Self::ModelsLs => "models.ls",
            Self::ProxyKeys => "proxy.keys",
            Self::ProxyRelay => "proxy.relay",
            Self::ProxyRevoke => "proxy.revoke",
            Self::Read => "read",
            Self::Resize => "resize",
            Self::Rm => "rm",
            Self::Discover => "rpc.discover",
            Self::Run => "run",
            Self::ScreenWatch => "screen.watch",
            Self::Script => "script",
            Self::SecretLs => "secret.ls",
            Self::SecretRm => "secret.rm",
            Self::SecretSet => "secret.set",
            Self::Send => "send",
            Self::SessionsLs => "sessions.ls",
            Self::SlotFree => "slot.free",
            Self::SlotLimits => "slot.limits",
            Self::SlotLs => "slot.ls",
            Self::SlotTake => "slot.take",
            Self::State => "state",
            Self::Input => "terminal.input",
            Self::TerminalKeys => "terminal.keys",
            Self::TerminalProcs => "terminal.procs",
            Self::ReadOnly => "terminal.readonly",
            Self::TerminalResize => "terminal.resize",
            Self::ToolsCheck => "tools.check",
            Self::ToolsProxy => "tools.proxy",
            Self::Upload => "upload",
            Self::Wait => "wait",
        }
    }

    /// The method with this wire name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "account.add" => Some(Self::AccountAdd),
            "account.answer" => Some(Self::AccountAnswer),
            "account.login" => Some(Self::AccountLogin),
            "account.ls" => Some(Self::AccountLs),
            "account.rm" => Some(Self::AccountRm),
            "account.set" => Some(Self::AccountSet),
            "account.status" => Some(Self::AccountStatus),
            "account.usage" => Some(Self::AccountUsage),
            "account.use" => Some(Self::AccountUse),
            "acp.answer" => Some(Self::Answer),
            "acp.mode" => Some(Self::Mode),
            "acp.model" => Some(Self::Model),
            "acp.set" => Some(Self::Set),
            "agents" => Some(Self::Agents),
            "agents.install" => Some(Self::AgentsInstall),
            "agents.match" => Some(Self::AgentsMatch),
            "attach" => Some(Self::Attach),
            "changes" => Some(Self::Changes),
            "code.find" => Some(Self::CodeFind),
            "code.grep" => Some(Self::CodeGrep),
            "code.outline" => Some(Self::CodeOutline),
            "doctor" => Some(Self::Doctor),
            "emit" => Some(Self::Emit),
            "events" => Some(Self::Events),
            "exec" => Some(Self::Exec),
            "file.read" => Some(Self::FileRead),
            "file.write" => Some(Self::FileWrite),
            "flow.report" => Some(Self::FlowReport),
            "get" => Some(Self::Get),
            "handover" => Some(Self::Handover),
            "handover.check" => Some(Self::HandoverCheck),
            "heartbeat" => Some(Self::Heartbeat),
            "hello" => Some(Self::Hello),
            "install.back" => Some(Self::InstallBack),
            "install.find" => Some(Self::InstallFind),
            "install.ls" => Some(Self::InstallLs),
            "install.stage" => Some(Self::InstallStage),
            "install.swap" => Some(Self::InstallSwap),
            "keys" => Some(Self::Keys),
            "kill" => Some(Self::Kill),
            "label.set" => Some(Self::LabelSet),
            "ls" => Some(Self::Ls),
            "machine.add" => Some(Self::MachineAdd),
            "machine.ls" => Some(Self::MachineLs),
            "machine.rm" => Some(Self::MachineRm),
            "machine.stats" => Some(Self::MachineStats),
            "mcp.enable" => Some(Self::McpEnable),
            "mcp.list" => Some(Self::McpList),
            "mcp.remove" => Some(Self::McpRemove),
            "mcp.set" => Some(Self::McpSet),
            "models.ls" => Some(Self::ModelsLs),
            "proxy.keys" => Some(Self::ProxyKeys),
            "proxy.relay" => Some(Self::ProxyRelay),
            "proxy.revoke" => Some(Self::ProxyRevoke),
            "read" => Some(Self::Read),
            "resize" => Some(Self::Resize),
            "rm" => Some(Self::Rm),
            "rpc.discover" => Some(Self::Discover),
            "run" => Some(Self::Run),
            "screen.watch" => Some(Self::ScreenWatch),
            "script" => Some(Self::Script),
            "secret.ls" => Some(Self::SecretLs),
            "secret.rm" => Some(Self::SecretRm),
            "secret.set" => Some(Self::SecretSet),
            "send" => Some(Self::Send),
            "sessions.ls" => Some(Self::SessionsLs),
            "slot.free" => Some(Self::SlotFree),
            "slot.limits" => Some(Self::SlotLimits),
            "slot.ls" => Some(Self::SlotLs),
            "slot.take" => Some(Self::SlotTake),
            "state" => Some(Self::State),
            "terminal.input" => Some(Self::Input),
            "terminal.keys" => Some(Self::TerminalKeys),
            "terminal.procs" => Some(Self::TerminalProcs),
            "terminal.readonly" => Some(Self::ReadOnly),
            "terminal.resize" => Some(Self::TerminalResize),
            "tools.check" => Some(Self::ToolsCheck),
            "tools.proxy" => Some(Self::ToolsProxy),
            "upload" => Some(Self::Upload),
            "wait" => Some(Self::Wait),
            _ => None,
        }
    }

    /// What the method does.
    #[must_use]
    pub fn summary(self) -> &'static str {
        match self {
            Self::AccountAdd => "Make an account: an empty config folder of mode 0700 under `accounts/<provider>/<name>`, or with `folder` a link to that existing folder, adopted in place; a folder holding one of the record's `setup_files` is refused (`ACCOUNT_SETUP`). `token_file`, a file of mode 0600 on this host, is copied in as the account's setup token. The same call twice is one account. `machine` runs it on that machine against its own accounts and records, over its held link; `folder` and `token_file` are paths there and the result is that machine's.",
            Self::AccountAnswer => "The answer to the account's running remote login (`account.login` with `remote`), delivered the way its record's `remote_login.answer` says: `paste` types it into the login, `callback` fetches it on the host (only a `http://localhost:` or `http://127.0.0.1:` address); `none` takes no answer and is refused. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AccountLogin => "The record's `login` in a redacted terminal `login-<provider>-<name>` with the account's folder set; a second call while it runs returns the same terminal. shed kills it after 600 s; when it ends shed runs `account.status`. `file_at` is when the credentials file was last written before it, the same for a call that joins it; `account.status` with it tells whether the login wrote only that file. With `token`, the record's `token.command` runs instead, and shed saves the setup token it prints, read off the unredacted screen, to the account's 0600 token file. With `remote`, the record's `remote_login.command` (else `login`) runs with `open`, `xdg-open` and `BROWSER` shadowed so no browser opens on the host, and the call waits up to 30 s for the sign-in link, and for the one-time code when the record has a `code`: the result carries them unredacted, and `answer` says how `account.answer` finishes it; the terminal stays redacted. `machine` runs the login on that machine, over its held link: its terminal comes back as `<machine>/login-<provider>-<name>`, a `remote` link comes back to the caller, `account.answer` with the same `machine` finishes it there, and a saved token or credential stays on that machine.",
            Self::AccountLs => "The accounts, per provider `default` first, then in the order `auto` picks: what shed last read of each, its token's dates (never the token), the setup files its folder holds and the terminals on it. A reading older than the record's `usage.fresh` (without a usage or balance probe, or signed out and not drifted: half an hour) is read again in the background, as the server does by itself every minute. A session's login error sets `retry_at` too. While its keychain item and credentials file differ (`drift` is `drifted`), `flow.state` says whether it needs a login. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AccountRm => "The record's `logout`, then the account's folder (an adopted one: only its link), its token and its readings; refused for `default` and while its login runs. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AccountSet => "Set a named account's end date (`ends`, `YYYY-MM-DD` in UTC; without it the date is cleared). From the day before it, `auto` picks the account no more (lanes already on it stay), `account.ls` shows it `ending`, then `ended`, and the server warns once per account and date on its log. A sign-in from then on (a login, or a newly saved token) clears the date; a later date moves it and warns again when that one nears. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AccountStatus => "Run the record's status command and usage probe for the account now, and keep what they say. With `file_at` (a login's, once it ended) it fails with `ACCOUNT_SIGNED_OUT` when that login wrote only the credentials file and the keychain item still differs, with the command that writes both. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AccountUsage => "Each account's tokens and cost per day and per ACP agent on this machine, from `from` to `to` (`YYYY-MM-DD`, both included), by day, then provider, account and agent; `account` and `agent` filter them. Each usage reading of a lane on an account adds to its day's row (its own cost, else its tokens by the record's `[price]`; `\"unknown\"` without either); a day is the machine's local date. Rows are kept `keep_days` of `[usage]` in the config file days (default 90); an invalid date is `INVALID_PARAMS`.",
            Self::AccountUse => "Make a named, ready account the provider's preferred one, which `auto` picks first while it is ready and not limited, and move every live ACP or stream lane of the provider on `auto` or `default` to it: the lane stops its agent (a busy one once its tool call ends), copies the session's `session_files` and loads the session on the account, now on `auto`; a lane that was mid-turn or rate-limited gets one prompt to go on. Refused for `default`, an unknown, signed-out, limited or set-up account. Without `name` it only drops the preference. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::Answer => "Answer a form an ACP agent put to a person (the `question` event, open in `session.questions`; the lane was started with `run`'s `questions`): `accept` with `content`, each answered field's value by its id, `decline`, or `cancel`. `request` names the form by its id and may be left out while only one is open. An unknown id, a missing required field, a value that does not fit its field, or `content` without `accept` is refused with `INVALID_PARAMS`, and the form stays open. The bridge emits `question_closed` with the `outcome` and the ids of the answered fields; the values go to the agent only, never to an event, the session's transcript or a log.",
            Self::Mode => "Switch an ACP terminal's mode to one of its `session.modes`: its bridge asks the agent (`session/set_mode`) and emits `mode` with the new mode, kept as `session.mode`. An id the session does not offer, or a session with no modes, is refused with `INVALID_PARAMS` and nothing is sent.",
            Self::Model => "Switch an ACP terminal's model to one of its `session.models`: its bridge asks the agent (`session/set_config_option`, the `model` option) and emits `session` with the new `model`.",
            Self::Set => "Change an ACP terminal's `effort` or `policy`, each one given. A change the session can make live (its `effort_live`, `policy_live`) is made at once: `live`. Otherwise nothing changes and the answer is `restart_needed`; called again with `confirm`, the bridge stops the agent once its turn ends, starts it with the new setting and loads the same session (its id and history kept): `restarted`. An effort outside the provider record's `efforts` or a policy the stream driver has no flags for is refused with `INVALID_PARAMS`. The bridge emits `session` with the new values.",
            Self::Agents => "Each agent shed has a provider record for or has installed, by id, as `shed agents --json` prints it: the record (its limit and login-expired lines, hooks and program facts), its `source` (`built-in` or the user file in `<config>/providers/` that adds or overrides it) and the installed adapter. A bad user file is skipped (`shed doctor` names it). `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::AgentsInstall => "Install agent `id` from the registry, or update it to the registry's version, as `shed agents add <id> --update` does, in a terminal `agents-install-<id>`: its output is the progress, its exit code the outcome, and `agents` lists the result. A second call while it runs returns the same terminal. Only a local-socket client may call it, as it runs installers on the host: a machine link's connection (a paired or linked client) is `LOCAL_ONLY` and nothing runs.",
            Self::AgentsMatch => "Apply agent `id`'s limit and auth rules to `text` (a pane's screen, a reply): the first line that says a usage limit was hit with its reset time, and the first that says the login expired, wherever they are in it. An ACP lane is stricter with a reply: there a limit counts only at the start of the last line. An agent with no record matches nothing. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.",
            Self::Attach => "Take over the terminal. After the response the server writes a redraw (clear, then the screen text) and the program's raw output, and closes the connection when the program's PTY closes. The client sends only notifications from then on (`terminal.input`, `keys`, `resize`); detaching is closing the connection.",
            Self::Changes => "Stream server-wide changes: accounts added, removed or changing flow state, links added, removed or changing flow state (`down`, `reconnecting`, `up`, `slow`, `hung`), and secrets set or removed, each one line by name only, never a token, key or secret value. After the response the server writes one change per line as it happens, and never closes the connection; closing it unsubscribes. Nothing is replayed: read `account.ls`, `machine.ls` and `secret.ls` once after subscribing. Account states are checked after each `account.*` call and once a minute. A client more than 1,024 changes behind gets `{\"jsonrpc\":\"2.0\",\"method\":\"lagged\"}` and the connection is closed; it subscribes again and reads the lists again. A connection that sent `heartbeat` gets `{\"jsonrpc\":\"2.0\",\"method\":\"heartbeat\"}` lines when idle.",
            Self::CodeFind => "The files under `root` that best answer `query`'s words, best first: the top 10 (`top`, at most 50) of a stated `total`. A word earns points in a file's name, its folders, its symbols' names and its lines; the sum is multiplied by the words that earned any and halved for a test. Each file names its score, short `why` reasons and the symbols that earned them. The walk and its limits are `code.grep`'s. `machine` searches there.",
            Self::CodeGrep => "The lines under `root` that match, grouped by the symbols around them, in name order. The walk keeps to `.gitignore` and `info/exclude`, skips `.git`, dot names without `hidden`, symlinks and binary files. A line over 4,096 bytes comes back `clipped` with its `length`. Over 20,000 files, 250 rows, 256 MiB or 10 s is `LIMIT`. `machine` searches there.",
            Self::CodeOutline => "A file's functions, types, sections and blocks in file order, each with its kind, name, lines and depth, by line rules for Rust, TypeScript/JavaScript, Python, Markdown and TOML and by indentation for other files. Over 2,000 symbols or 256 MiB is `LIMIT`. `machine` reads it there.",
            Self::Doctor => "The checks `shed doctor` prints, from the same code, each `check` (`job`, `loaded`, `socket`, `version`, `update`, `log`, `memory`, `provider`, `account`, `token`, `secrets`, `flows`), its `status` (`ok`, `warn` or `fail`) and its `detail`, with the fix when it is not `ok`. Read only; it names files and accounts, never a secret's or token's value. `machine` asks that machine, over its held link.",
            Self::Emit => "Emit one of an ACP terminal's structured events (`turn`, `text`, `tool_call`, `plan`, `mode`, `approval_request`, `approved`, `question`, `question_closed`, `reply`); its bridge (`shed run --acp`) calls this. Other events are refused.",
            Self::Events => "Stream events. After the response the server writes one event per line (see Events) for the terminals carrying every one of `labels`, first those after `since` still kept (the last 4,096 events, and each terminal's last 256 `text` chunks before them), and never closes the connection; closing it unsubscribes. When events after `since` are gone it first writes `{\"jsonrpc\":\"2.0\",\"method\":\"reset\",\"params\":{\"seq\":N}}`: those up to `N` are lost. A client more than 4,096 events behind gets `{\"jsonrpc\":\"2.0\",\"method\":\"lagged\",\"params\":{\"seq\":N}}` and the connection is closed; it resumes with `since`. A connection that sent `heartbeat` gets `{\"jsonrpc\":\"2.0\",\"method\":\"heartbeat\"}` lines when idle.",
            Self::Exec => "Run a program without a terminal in a process group of its own, `stdin` fed to it and `env` over the server's variables (kept in memory only), and answer with its exit code (128 + the signal when one ended it) and the exact bytes it wrote. The group is ended when the program returns or `timeout` seconds pass (`IO`); output over `REPLY_LIMIT` bytes is `IO`, never cut. `machine` runs it there, over the held link. `sandbox` runs it inside `srt` with those rules, as `run`'s does (`docs/hosts/sandbox.md`). `slot` runs it only once that slot is taken on the machine it runs on, held until it ends; not taken within its `wait_s` is `IO` and nothing ran.",
            Self::FileRead => "A file's bytes, or with `lines` only that span's; over `REPLY_LIMIT` bytes is `IO`. `machine` reads it there.",
            Self::FileWrite => "Replace a file with `data`: written to a temp file beside it, then renamed over it, its mode kept, or `mode` when given (the temp file has it before any byte is written). `machine` writes it there.",
            Self::FlowReport => "Each flow's table counts (#309): its mode, the subjects it tracks, how often each row fired, the facts it never took, the `never` rows that fired and the `stuck` reasons, all kept in `flow-counts.json` since they were first kept. `machine` asks that machine, over its held link.",
            Self::Get => "One terminal.",
            Self::Handover => "Hand over to the binary the server was started from, which must be `build`: after the same check as `handover.check` it answers, waits up to 10 s for the other requests in flight, then replaces itself in place on the same process id, keeping the socket and every running terminal (screen, children and exit statuses). Every connection is closed: a closed connection means reconnect and ask again; `events` with `since` gets `reset`. A refused or failed handover leaves the server serving as it was.",
            Self::HandoverCheck => "Would the server hand over to the binary at `candidate`: it runs `<candidate> serve --preflight`, which must name `build`, read the state file and inherit this server's handover format, and speak the protocol of every live ACP bridge. Changes nothing; `HANDOVER_REFUSED` says why not.",
            Self::Heartbeat => "Keep the connection alive. Once a connection sends one, the server closes it when nothing comes from it for 30 s (two missed beats of 15 s), and writes a `heartbeat` line every 15 s into its idle `events` stream. A write the client does not take within 30 s also closes any connection.",
            Self::Hello => "The handshake; must come first on every connection. Another product, or a protocol range that does not overlap the server's, is refused with `SHED_VERSION`. A client's `client` names it: the server stamps it as the `source` of each terminal the connection runs (else the `tool`'s name, else `unknown`).",
            Self::InstallBack => "Renames `<dest>.prev` over the live binary, once `<dest>.prev --version` answers; else `UNSTAGED` and nothing moves. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.",
            Self::InstallFind => "A release's `SHA256SUMS`, read on the main host; none there yet is `NO_RELEASE`. `tool` must be `shed` or the tool the client named at `hello`, else `NOT_OWN_BINARY`.",
            Self::InstallLs => "The `--version` line of `<dest>`, `<dest>.new` and `<dest>.prev`. `dest` must be shed's own binary or the tool's the client named at `hello`, else `NOT_OWN_BINARY`.",
            Self::InstallStage => "Downloads `<tool>-<arch>-<os>` to `<dest>.new.part`, checks its sha256 against `SHA256SUMS`, makes it 755, checks that its `--version` contains `build` and renames it to `<dest>.new`; the live binary is untouched. A failed check removes the file and is `UNSTAGED`, naming it (`asset`, `download`, `checksum`, `version`); `build` already staged fetches nothing. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.",
            Self::InstallSwap => "Keeps the live binary as `<dest>.prev` (a hard link) and renames `<dest>.new` over it, once `<dest>.new --version` answers with `build`; else `UNSTAGED` and nothing moves. Live already `build`: nothing. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.",
            Self::Keys => "Press keys by name (`enter`, `esc`, `ctrl+c`, `up`, …); nothing is sent if any name is unknown.",
            Self::Kill => "End the terminal's whole process tree (SIGTERM, then SIGKILL); returns the exited terminal.",
            Self::LabelSet => "Change a terminal's labels, in order: `k=v` sets `k` to `v` and a bare `k` removes it, with `run`'s key rules (non-empty, no `=`); `<machine>/<name>` changes one on a linked machine. The terminal's events carry the new labels from a `labels` event on. `source` is the server's stamp (`hello`'s `client`), not a label: setting or removing it is refused with `INVALID_PARAMS`, and `run` drops a `source` label.",
            Self::Ls => "List terminals, by name; `labels` keeps those that carry every given label, `parent` the children of that terminal.",
            Self::MachineAdd => "Add a machine to the list, as `shed machine add` does: the server writes its line in the config file and starts holding its link. The same name and target again is the same machine; another target or `ssh_config` under a taken name replaces its line and links it again. `ssh_config` is a file given to `ssh -F` for every connection to the machine; one that is not an absolute path to a file only the server's user may write is refused. `machine.ls` shows the caller as `by`.",
            Self::MachineLs => "Every machine in the list, and those removed in the last 24 h: its target and its own `ssh_config` if it has one, its place in the machine flow (`added`, `up`, `offline`, `draining`, `key_changed`, `removed`; since when, by which row), `by`, who last added or removed it (a caller's name, or `file` for a hand edit of the config file), and its held link's `flow`, `last_up`, `error` and, once up, the shed there (`hello`), `os`, `arch`, `home` and `proxy`. The server is the list's one writer: `machine.add` and `machine.rm` write the config file, and the file and the held links are compared each minute, and at once when the file's modified time moves, so a hand edit is seen and logged `by: file`.",
            Self::MachineRm => "Remove a machine from the list, as `shed machine rm` does: the server drops its line from the config file and its held link, and `machine.ls` shows it `removed`, with the caller as `by`, for 24 h. Removing one that is not there is a no-op.",
            Self::MachineStats => "The machine's health now: load per CPU, memory pressure (percent of memory not available, and on macOS the kernel's level `mem_level`: `normal`, `warn` or `critical`), free and total memory, swap used and pages swapped out since boot, free and total space on the volume of the state file, CPUs, uptime and the terminals by state (the reported state while running, else `running`; `exited`). The server keeps one sample a minute for 24 h; `since` (unix seconds) adds those after it as `history`. `top` adds that many processes using the most CPU (`top_cpu`) and the most memory (`top_mem`), each naming the terminal whose tree holds it; `machine` asks that machine, over its held link.",
            Self::McpEnable => "Enable or disable a host-level MCP server by name. Disabled servers stay saved in `mcp-servers.json` but are not injected into ACP runs by default.",
            Self::McpList => "Host-level MCP servers saved on this host, sorted by name. Secret and environment references stay by name, plain values are redacted to `***`, and `secrets` reports whether each referenced `secret:NAME` exists in shed's secret store (never values).",
            Self::McpRemove => "Remove a host-level MCP server definition by name (idempotent). Stored secrets under `shed/mcp` or another scope are not removed.",
            Self::McpSet => "Add or replace a host-level MCP server definition (`stdio`, `http`, or `sse`), persisted in `mcp-servers.json`. `secret:NAME` refs default to the `shed/mcp` secret scope unless `keys` is set. Plain values that look like raw credentials are refused so secrets never land in config; returns the saved server with plain values redacted.",
            Self::ModelsLs => "The models each ACP agent last reported on each account, kept in the state folder with no session running: per agent and account, in that order, the `[id, name]` pairs in the agent's order as `session.models` gave them, when (`seen`, unix ms) and `age_secs`; `agent` and `account` filter them. Each `session` event of an ACP lane that carries models replaces its agent and account's row (a lane on no account counts as `default`); a stream lane's models are its record's and are not kept. Once a day `shed serve` starts each installed ACP agent on each ready account whose row is missing or 24 h old or more in a scratch folder, keeps the models it reports, and closes it without a prompt; a failed start keeps the old row and is tried on the next day's pass. `probe = false` under `[models]` in the config file turns it off.",
            Self::ProxyKeys => "The token proxy's per-run keys, newest first: each one's id, terminal, run id, account, state and `flow` (issued, in use or ended); never a key.",
            Self::ProxyRelay => "Server to server, over a held link: this machine's loopback relay port, kept for good, and a fresh socket path the main host's next forward binds; the relay passes bytes to it and holds no key or token.",
            Self::ProxyRevoke => "The key stops signing at once; an unknown id is `INVALID_PARAMS`.",
            Self::Read => "The visible screen, or with `history` the scrollback and screen, as plain text; `lines` keeps the last N lines. Every read returns a `cursor`; with `since: <cursor>` only what is new: the lines that scrolled off since (`lost: N` when scrollback dropped N of them first), then the screen only when it changed (`changed`), so nothing new is an empty `text`. ACP: the transcript as text, or with `events` its events (each with its `seq`), paged by `before` and `n`, or with `since` only those after its `seq`.",
            Self::Resize => "Resize the terminal; the program gets SIGWINCH.",
            Self::Rm => "Remove an exited terminal, its ACP session closed; returns it as it was.",
            Self::Discover => "The whole API as one OpenRPC document, as `shed schema` prints it (`docs/shed.openrpc.json`): every method's params and result, the streamed events and screen updates, and the error codes, as JSON Schema. Needs no `hello`.",
            Self::Run => "Start a terminal. For a fresh local ACP launch, `fork` names an existing provider session to branch at its current tip. Check the source session's `capabilities.fork` first. The new bridge checks the handshake and requests `session/fork` once. Unsupported, refused and same-ID forks fail without starting a blank conversation or loading the parent. The child carries `lineage.kind=fork` and `lineage.parent` labels. Wait for its session event before sending a prompt. Do not combine with `resume`, `replace`, `warm` or `machine`. The terminal's `source` is the running client's `hello` `client`, else its `tool`'s name, else `unknown`; a `source` label is dropped. `name` defaults to the first free `tN`; `keep` brings it back as a shell in its cwd after a server restart; `rows` and `cols` default to `$SHED_SIZE` (`RxC`) of the server, else 50x200. ACP: `mcp_servers` (stdio, `http`, `sse`, in ACP's shapes) go to the agent; their env and header values are never saved or shown. Unless `no_default_mcp` is set, enabled host-level MCP servers (`mcp.list`) and project `<repo>/.agents/tools.toml` / `.mcp.json` in `cwd` are merged under `tools` (resumed sessions keep their saved resolved servers); without `trust_project` a project server that runs a command (stdio) or reads a secret or env key refuses the run. `meta` (an object) goes unchanged as the session's `_meta`. `questions` (ACP, default off) tells the agent it may put a form to a person: each is a `question` event, holds the lane `blocked` with kind `question`, and waits for `acp.answer` with no time limit, so ask for it only when somebody can answer. Without it the agent is told nothing and a form is refused. `no_hibernate` keeps the agent running when idle. `mem_max_mb` (default the server's `$SHED_MEM_MAX`, e.g. `4G`) limits the process tree's memory, and a `mem-limit` event (with `notify`, a `[shed] <name> mem-limit …` line to the parent) says what was ended: on Linux with a user systemd that has the memory controller the program runs in its own scope with `MemoryMax` and the kernel ends a process (the agent's children are ranked first); elsewhere, once the tree is over for two samples in a row, the sampler ends the largest process the agent started (SIGTERM, SIGKILL 2 s later), and an agent over it by itself is only reported. The sampler is a guard against sustained use, not a hard limit: a fast allocation can pass it between samples. `warm` takes the ready spare session of the same recipe (agent, command, cwd, policy, MCP servers, meta, size), renamed to `name` with these labels, and starts the next spare; spares are listed as `.warm-N`, at most `$SHED_WARM_MAX` (default 2) of them, each killed after `$SHED_WARM_IDLE` seconds (default 600) unused. `parent` links it to the terminal that started it: when the parent's program ends the child is killed too, unless `outlive`; with `notify` a `[shed] <name> blocked|error|exited …` line is typed into the parent (a prompt for an ACP parent) when the child blocks, errors or ends, once per piece of news, held while the parent reports `working`. `account` (ACP, on the main host) runs the agent on that account of its provider (`account.ls`): its folder variable set, its token too while its own login is signed out, none of the record's `scrub` and `cache.api_vars` inherited, and a caller `env` setting any of them refused; `meta` and the command are unchanged, and the token is kept in memory only. `policy` `judge` (ACP) runs `judge` (argv) in the terminal's cwd for each permission request, with one JSON object on its stdin: `name`, `labels`, `cwd`, `tool_call` (the agent's ACP `toolCall`: `kind`, `title`, `rawInput`, `locations`, …; `null` when it sent none) and `options` (each `id`, `name`, `kind`); it answers on stdout with `{\"decision\": \"allow\" | \"deny\", \"reason\": \"…\"}`. `allow` picks the first `allow_once` option, else `allow_always`, so a later call still reaches the judge; `deny` picks the first `reject_once`, else `reject_always`; with no such option the request is cancelled. It fails closed: a judge that does not start, exits non-zero, takes over `judge_secs` (default 30) or prints no verdict is a `deny` with that reason. The `approved` event records `by: judge`, the `decision` and the `reason`. `sandbox` runs the program (ACP: the agent, each time the bridge starts it) inside `srt` with rules shed writes on that machine: the caller's `read`, `write`, `deny`, `hosts`, `sockets` and `mach`, the agent record's `[sandbox]`, and shed's own denies; a `write` that holds shed's state, its config or the folder `srt` or shed is in is `INVALID_PARAMS`, `keep` or `warm` with it is `INVALID_PARAMS`, and no `srt` there is `SANDBOX_MISSING` (`docs/hosts/sandbox.md`).",
            Self::ScreenWatch => "Stream a running terminal's screen. After the response the server writes screen updates (see Screen updates), at most 20 a second: the full screen first (none when `since` is the screen's current `seq`), then the rows that changed. It closes the connection when the program's PTY closes. The connection still takes requests; their responses are not written.",
            Self::Script => "Run a program in shed's JavaScript subset (the body of an async function, at most 256 KiB) beside the terminals: `shed.<method>(params)` calls a method by its wire name through the same path a request takes, and what the program returns is `result`. A read (`ls`, `get`, `read`, `wait`, `machine.stats`, `machine.ls`, `agents`, `agents.match`, `rpc.discover`, `sessions.ls`, `doctor`, `terminal.procs`) is called as it is; any other method that acts is first shown to the guard of `[script]` in the server's config file (one process for the run, one JSON line each way per call, or with `guard_per = \"call\"` a process per call), and with none configured it is refused; streams, a person's input and the connection's own methods are refused (`NOT_IN_SCRIPT`). `caller` goes to the guard unchanged. Steps, live memory, calls, logs and the deadline (`timeout`, 60 s, at most 600) bound a run. The reply is `{result, logs, calls, acting, ms}` or, when the program failed, `{error, …}`; `acting` lists every guarded call with its params and its result or error. With `check` it is parsed and compiled only. Closing the connection cancels the calls in flight; `machine` runs it there, over the held link.",
            Self::SecretLs => "shed's own secrets by name, with when each was saved; never a value.",
            Self::SecretRm => "Removes one of shed's own secrets; twice is once.",
            Self::SecretSet => "Saves one of shed's own secrets (a VM provider's key) on the main host: a Keychain item on macOS, a 0600 file elsewhere. The value is never logged, saved in the state file or returned.",
            Self::Send => "Paste text into the terminal, then press enter: bracketed when the program has turned bracketed paste on, unless `no_paste`; no enter with `no_enter`. While a person has an unsent line (typed through `terminal.input`), the send waits until they press enter or clear it (`ctrl+u`, `ctrl+c`), or `DRAFT_HELD` once `draft_wait` seconds (default 60, 0 off) pass after their last key, writing nothing. Sends go in one at a time, each whole. ACP: plain text goes to the bridge as one prompt, newlines and all (`no_enter` and `no_paste` do nothing); text starting with `RS` (`\\x1e`) must be whole frames, each `RS`, one JSON input and a newline, else `INVALID_PARAMS` and nothing is written. A person's unsent line holds it as above. A prompt makes the lane `working` as it is written, so a held one leaves the state as it was. ACP, `steer`: the message joins the running turn instead of starting one after it. When no turn is running, or none can take it, it is sent as a prompt, once. The call returns as the message is written; its `steer` event, with the `id` given here, says what became of it: `joined`, `new_turn` or `failed`. A failed message is not sent again by itself. The agent must have the capability `steer`, else `INVALID_PARAMS` and nothing is written. `attachments` (`upload` handles) go with the text: a PTY terminal gets each file's path after the text, space-separated; an ACP bridge sends each with the next prompt as a block the agent declared (`promptCapabilities`): an image or audio file up to 5 MB as an `image` or `audio` block, a UTF-8 text file under 1 MB as an embedded `resource`, anything else as a `resource_link` to the saved file. An unknown handle is `INVALID_PARAMS`.",
            Self::SessionsLs => "The sessions shed ran and still keeps (see Session records), newest first, as `shed agents sessions --json` prints them; `agent`, `labels` (every one) and `source` filter them. A record written before labels and source were kept has neither.",
            Self::SlotFree => "Ends this connection's slot early and admits the next in line; none held changes nothing.",
            Self::SlotLimits => "Sets how many heavy commands run at once and per kind, kept in `slots.json` beside the state file; unset is 3 and no kind limit. A raised limit admits the waiting at once; a lowered one ends no running slot.",
            Self::SlotLs => "The limits and the line of heavy commands: the running tickets first, then the waiting ones in order.",
            Self::SlotTake => "Joins this machine's line of heavy commands and answers once admitted: while fewer than `max` run, and fewer than its kind's limit run of its kind; a ticket held back by its kind does not hold back the ones behind it. Once `wait_s` seconds pass first it answers `admitted: false` and leaves the line. The slot is this connection's: it ends with `slot.free` or when the connection closes, however the holder ended. A second `slot.take` on the connection gives up its first slot.",
            Self::State => "Report the terminal's state (`working`, `blocked`, `done` or `error`) with an optional note; a program can also print `ESC ] 7501 ; state=<s>[;note=<n>] BEL`, which never reaches the screen. The terminal also speaks the Program Status Protocol (OSC 7501, revision 0.4): `state=<s>[:<key>=<value>]…` with `idle` and `clear`, `id`, `kind`, `progress`, `app` and base64 `title` and `msg`, and answers the probe `ESC ] 7501 ; ?`. A report with an `id` is a record of its own (`records`); on exit `working` and `blocked` ones are dropped.",
            Self::Input => "Type text into the terminal as a person: written as it is, and a line left unsent holds `send`s until enter, `ctrl+u` or `ctrl+c`. `attachments` go with the text as in `send`.",
            Self::TerminalKeys => "Press keys by name as a person, as `keys`; `ctrl-x` is `ctrl+x`. Like `terminal.input`, a line left unsent holds `send`s.",
            Self::TerminalProcs => "The terminal's live process tree, parents first, each with its `depth` below the terminal's own process, its CPU (percent of one core over its life, and `cpu_ms`, its CPU time, whose difference over two reads is a share), memory, age and command line; `own` marks the agent's own processes, not work it started. A terminal that is not running has none.",
            Self::ReadOnly => "Mark the terminal read-only for this connection: from then on, until it closes, the connection's `send`, `keys`, `resize`, `attach`, `terminal.input`, `terminal.keys` and `terminal.resize` to the terminal are refused with `READONLY`. The connection may resize only the terminals it has not marked.",
            Self::TerminalResize => "Resize the terminal, as `resize`; without `terminal`, the one this connection watches.",
            Self::ToolsCheck => "Whether `agent` could start with the resolved `tools` on this host, starting nothing: each server it would get, directly or through `shed mcp proxy`, and each server or CLI it would lack. Unless `no_default_mcp` is true, enabled host-level MCP servers (`mcp.list`) are merged with any project `<repo>/.agents/tools.toml` / `.mcp.json` found in `cwd`, then with `tools`. Unless `trust_project` is true, a project server that runs a command (stdio) or reads a secret or env key is refused and project CLIs are not probed. A server is proxied when the agent does not take its transport (the record's `[capabilities]` `mcp_http` and `mcp_sse`, over which the agent's last ACP handshake wins; unknown is stdio only), when it lists `tools` or when it names a key. A key is looked up by name only, never read: `secret:NAME` in shed's store under the server's `keys` scope (defaulting to the list's `keys` scope, or `shed/mcp` for host servers), `env:NAME` in the server's environment. Each host, `tools` or trusted project CLI's probe runs (5 s).",
            Self::ToolsProxy => "`shed mcp proxy`'s own call: the server `terminal`'s `run` listed under `server`, each key read from its store or the environment, for the proxy to hold in memory. Refused for a terminal or server `run` did not list.",
            Self::Upload => "Save a file for a terminal's prompts, one chunk a call: a `file` starts a new upload in the terminal's own folder, named `<n>-<file>`; a `handle` continues it at `offset`, which must be the bytes saved so far. A file past the server's `$SHED_UPLOAD_MAX` (`200M`, `4G`; default `1G`) is `LIMIT` and deleted. `send`'s `attachments` names it by `handle`; `rm` deletes the folder.",
            Self::Wait => "Answer once the reported state is one of `until` (`idle` too, from the `idle_after` fallback; `blocked` only of `kind`, if given) or a visible screen line matches the pattern `output` (`matched`), the program exits (`exited`) or `timeout` seconds pass (`timeout`). With `output`, `exited` comes once the program's last output is read and has no match; that read takes at most a second, and never longer than `timeout`. The server blocks; nothing polls. With `children`, `name` is a parent: `all` matches once no child is working (`terminal` is the parent), `any` on the next child that reports `done`, `blocked` or `error`, or exits (`terminal` is that child; `exited` when no child runs).",
        }
    }

    /// The field that names the machine a held link carries the request to, if any.
    #[must_use]
    pub fn route(self) -> Option<Route> {
        match self {
            Self::AccountAdd | Self::AccountAnswer | Self::AccountLogin | Self::AccountLs | Self::AccountRm | Self::AccountSet | Self::AccountStatus | Self::AccountUse | Self::Agents | Self::AgentsMatch | Self::CodeFind | Self::CodeGrep | Self::CodeOutline | Self::Doctor | Self::Exec | Self::FileRead | Self::FileWrite | Self::FlowReport | Self::MachineStats | Self::Run | Self::Script | Self::SlotLimits | Self::SlotLs => Some(Route::Machine),
            Self::AccountUsage | Self::AgentsInstall | Self::Attach | Self::Changes | Self::Emit | Self::Events | Self::Handover | Self::HandoverCheck | Self::Heartbeat | Self::Hello | Self::InstallBack | Self::InstallFind | Self::InstallLs | Self::InstallStage | Self::InstallSwap | Self::Ls | Self::MachineAdd | Self::MachineLs | Self::MachineRm | Self::McpEnable | Self::McpList | Self::McpRemove | Self::McpSet | Self::ModelsLs | Self::ProxyKeys | Self::ProxyRelay | Self::ProxyRevoke | Self::Resize | Self::Discover | Self::ScreenWatch | Self::SecretLs | Self::SecretRm | Self::SecretSet | Self::SessionsLs | Self::SlotFree | Self::SlotTake | Self::Input | Self::TerminalKeys | Self::ReadOnly | Self::TerminalResize | Self::ToolsCheck | Self::ToolsProxy => None,
            Self::Answer | Self::Mode | Self::Model | Self::Set | Self::Get | Self::Keys | Self::Kill | Self::LabelSet | Self::Read | Self::Rm | Self::Send | Self::State | Self::TerminalProcs | Self::Upload | Self::Wait => Some(Route::Name),
        }
    }

    /// Whether a connection that marked the terminal read-only is refused it.
    #[must_use]
    pub fn input(self) -> bool {
        matches!(self, Self::Answer | Self::Mode | Self::Model | Self::Set | Self::Attach | Self::Keys | Self::Resize | Self::Send | Self::Input | Self::TerminalKeys | Self::TerminalResize | Self::Upload)
    }

    /// Whether it is refused before the handshake.
    #[must_use]
    pub fn needs_hello(self) -> bool {
        !matches!(self, Self::Hello | Self::Discover)
    }

    /// How the method may be called inside a script.
    #[must_use]
    pub const fn in_script(self) -> crate::Access {
        match self {
            Self::AccountAdd | Self::AccountLs | Self::AccountRm | Self::AccountSet | Self::AccountStatus | Self::AccountUsage | Self::AccountUse | Self::Answer | Self::Mode | Self::Model | Self::Set | Self::CodeFind | Self::CodeGrep | Self::CodeOutline | Self::Exec | Self::FileRead | Self::FileWrite | Self::Keys | Self::Kill | Self::LabelSet | Self::MachineAdd | Self::MachineRm | Self::McpEnable | Self::McpRemove | Self::McpSet | Self::ProxyKeys | Self::ProxyRevoke | Self::Resize | Self::Rm | Self::Run | Self::SecretLs | Self::SecretRm | Self::Send | Self::State | Self::Upload => crate::Access::Guarded,
            Self::AccountAnswer | Self::AccountLogin | Self::AgentsInstall | Self::Attach | Self::Changes | Self::Emit | Self::Events | Self::Handover | Self::HandoverCheck | Self::Heartbeat | Self::Hello | Self::InstallBack | Self::InstallFind | Self::InstallLs | Self::InstallStage | Self::InstallSwap | Self::ProxyRelay | Self::ScreenWatch | Self::Script | Self::SecretSet | Self::SlotFree | Self::SlotLimits | Self::SlotTake | Self::Input | Self::TerminalKeys | Self::ReadOnly | Self::TerminalResize | Self::ToolsProxy => crate::Access::Refused,
            Self::Agents | Self::AgentsMatch | Self::Doctor | Self::FlowReport | Self::Get | Self::Ls | Self::MachineLs | Self::MachineStats | Self::McpList | Self::ModelsLs | Self::Read | Self::Discover | Self::SessionsLs | Self::SlotLs | Self::TerminalProcs | Self::ToolsCheck | Self::Wait => crate::Access::Read,
        }
    }
}

#[cfg(feature = "schema")]
impl Method {
    fn schemas(self, g: &mut SchemaGenerator) -> [Schema; 2] {
        use crate::{Account, AccountAdd, AccountAnswer, AccountLogin, AccountMoves, AccountName, AccountSet, AccountUse, AccountsParams, AgentInfo, AgentsInstall, AgentsParams, AnswerParams, Applied, CheckParams, CheckReply, Dest, DoctorCheck, DoctorParams, EmitParams, EventsParams, ExecParams, ExecResult, FileParams, FindParams, FindResult, GrepParams, GrepResult, Handover, HandoverCheckParams, HandoverParams, Hello, Install, KeyId, KeysParams, LabelSetParams, Login, LsParams, MachineInfo, MachineParams, MachineStats, MatchParams, Matched, McpEnableParams, McpRemoveParams, McpServerEntry, McpServerInfo, ModeParams, ModelParams, ModelsParams, OutlineParams, OutlineResult, Proc, ProxyKey, ProxyParams, ReadParams, ReadResult, Relay, Release, Report, ReportParams, ResizeParams, RunParams, SavedSecret, ScriptParams, ScriptResult, SecretName, SecretSet, SeenModels, SendParams, Server, SessionRecord, SessionsLsParams, SetParams, Slot, SlotLimits, Slots, SlotsParams, Source, Stage, StateParams, StatsParams, Swap, Taken, Target, TerminalInfo, TerminalParams, TerminalResizeParams, Upload, UploadParams, UsageDay, UsageParams, WaitParams, WaitResult, WatchParams};
        match self {
            Self::AccountAdd => pair::<AccountAdd, Account>(g),
            Self::AccountAnswer => pair::<AccountAnswer, Empty>(g),
            Self::AccountLogin => pair::<AccountLogin, Login>(g),
            Self::AccountLs => pair::<AccountsParams, Vec<Account>>(g),
            Self::AccountRm => pair::<AccountName, Empty>(g),
            Self::AccountSet => pair::<AccountSet, Account>(g),
            Self::AccountStatus => pair::<AccountName, Account>(g),
            Self::AccountUsage => pair::<UsageParams, Vec<UsageDay>>(g),
            Self::AccountUse => pair::<AccountUse, AccountMoves>(g),
            Self::Answer => pair::<AnswerParams, Empty>(g),
            Self::Mode => pair::<ModeParams, Empty>(g),
            Self::Model => pair::<ModelParams, Empty>(g),
            Self::Set => pair::<SetParams, Applied>(g),
            Self::Agents => pair::<AgentsParams, Vec<AgentInfo>>(g),
            Self::AgentsInstall => pair::<AgentsInstall, TerminalInfo>(g),
            Self::AgentsMatch => pair::<MatchParams, Matched>(g),
            Self::Attach | Self::Get | Self::Kill | Self::Rm => pair::<Target, TerminalInfo>(g),
            Self::Changes | Self::Heartbeat | Self::SlotFree => pair::<Empty, Empty>(g),
            Self::CodeFind => pair::<FindParams, FindResult>(g),
            Self::CodeGrep => pair::<GrepParams, GrepResult>(g),
            Self::CodeOutline => pair::<OutlineParams, OutlineResult>(g),
            Self::Doctor => pair::<DoctorParams, Vec<DoctorCheck>>(g),
            Self::Emit => pair::<EmitParams, Empty>(g),
            Self::Events => pair::<EventsParams, Empty>(g),
            Self::Exec => pair::<ExecParams, ExecResult>(g),
            Self::FileRead => pair::<FileParams, Vec<u8>>(g),
            Self::FileWrite => pair::<FileParams, Empty>(g),
            Self::FlowReport => pair::<ReportParams, Report>(g),
            Self::Handover => pair::<HandoverParams, Handover>(g),
            Self::HandoverCheck => pair::<HandoverCheckParams, Handover>(g),
            Self::Hello => pair::<Hello, Hello>(g),
            Self::InstallBack | Self::InstallLs => pair::<Dest, Install>(g),
            Self::InstallFind => pair::<Source, Release>(g),
            Self::InstallStage => pair::<Stage, Install>(g),
            Self::InstallSwap => pair::<Swap, Install>(g),
            Self::Keys => pair::<KeysParams, Empty>(g),
            Self::LabelSet => pair::<LabelSetParams, TerminalInfo>(g),
            Self::Ls => pair::<LsParams, Vec<TerminalInfo>>(g),
            Self::MachineAdd => pair::<MachineParams, Empty>(g),
            Self::MachineLs => pair::<Empty, Vec<MachineInfo>>(g),
            Self::MachineRm => pair::<Target, Empty>(g),
            Self::MachineStats => pair::<StatsParams, MachineStats>(g),
            Self::McpEnable => pair::<McpEnableParams, McpServerInfo>(g),
            Self::McpList => pair::<Empty, Vec<McpServerInfo>>(g),
            Self::McpRemove => pair::<McpRemoveParams, Empty>(g),
            Self::McpSet => pair::<McpServerEntry, McpServerInfo>(g),
            Self::ModelsLs => pair::<ModelsParams, Vec<SeenModels>>(g),
            Self::ProxyKeys => pair::<Empty, Vec<ProxyKey>>(g),
            Self::ProxyRelay => pair::<Empty, Relay>(g),
            Self::ProxyRevoke => pair::<KeyId, Empty>(g),
            Self::Read => pair::<ReadParams, ReadResult>(g),
            Self::Resize => pair::<ResizeParams, Empty>(g),
            Self::Discover => pair::<Empty, Value>(g),
            Self::Run => pair::<RunParams, TerminalInfo>(g),
            Self::ScreenWatch => pair::<WatchParams, Empty>(g),
            Self::Script => pair::<ScriptParams, ScriptResult>(g),
            Self::SecretLs => pair::<Empty, Vec<SavedSecret>>(g),
            Self::SecretRm => pair::<SecretName, Empty>(g),
            Self::SecretSet => pair::<SecretSet, Empty>(g),
            Self::Send => pair::<SendParams, Empty>(g),
            Self::SessionsLs => pair::<SessionsLsParams, Vec<SessionRecord>>(g),
            Self::SlotLimits => pair::<SlotLimits, Empty>(g),
            Self::SlotLs => pair::<SlotsParams, Slots>(g),
            Self::SlotTake => pair::<Slot, Taken>(g),
            Self::State => pair::<StateParams, TerminalInfo>(g),
            Self::Input => terminal_for_name(pair::<SendParams, Empty>(g)),
            Self::TerminalKeys => terminal_for_name(pair::<KeysParams, Empty>(g)),
            Self::TerminalProcs => pair::<Target, Vec<Proc>>(g),
            Self::ReadOnly => pair::<TerminalParams, Empty>(g),
            Self::TerminalResize => pair::<TerminalResizeParams, Empty>(g),
            Self::ToolsCheck => pair::<CheckParams, CheckReply>(g),
            Self::ToolsProxy => pair::<ProxyParams, Server>(g),
            Self::Upload => pair::<UploadParams, Upload>(g),
            Self::Wait => pair::<WaitParams, WaitResult>(g),
        }
    }

    fn stream(self, g: &mut SchemaGenerator) -> Option<Schema> {
        use crate::{Change, Event, ScreenUpdate};
        match self {
            Self::Changes => Some(g.subschema_for::<Change>()),
            Self::Events => Some(g.subschema_for::<Event>()),
            Self::ScreenWatch => Some(g.subschema_for::<ScreenUpdate>()),
            _ => None,
        }
    }
}
