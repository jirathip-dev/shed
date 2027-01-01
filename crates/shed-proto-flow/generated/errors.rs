/// The error codes: shed's own from -32000 down, then JSON-RPC's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    #[doc = "Client and server versions differ."]
    Version,
    #[doc = "A method other than `hello` came before the handshake."]
    NoHello,
    #[doc = "No terminal has that name."]
    NoSuchTerminal,
    #[doc = "Another terminal already has that name, or the run id asked for; the message names it."]
    NameTaken,
    #[doc = "The terminal is still running (`rm` needs it exited; `kill` it first)."]
    StillRunning,
    #[doc = "The program could not start."]
    SpawnFailed,
    #[doc = "The client marked the terminal read-only (`terminal.readonly`): no input, keys, resize or attach. A redacted terminal (a login's) refuses `attach` the same way."]
    ReadOnly,
    #[doc = "The machine a `<machine>/<name>` names has no link up (`machine.ls` says why)."]
    NoLink,
    #[doc = "`exec` or a file call failed: not found, denied, timed out, or its reply over `REPLY_LIMIT`."]
    Io,
    #[doc = "A person's unsent line held the `send` past `draft_wait`; nothing was written."]
    DraftHeld,
    #[doc = "The server will not hand over (`handover.check`, `handover`); the message says why, and nothing changed."]
    HandoverRefused,
    #[doc = "A `code.*` query went over one of its fixed limits, or an `upload` over `$SHED_UPLOAD_MAX`; the message names it, its value and where it stood."]
    Limit,
    #[doc = "No such provider or account, or the provider's record has neither `config_dir_var` nor `token_var`."]
    NoAccount,
    #[doc = "The account's folder holds one of the record's `setup_files`, a setup and not a login; the message names it."]
    AccountSetup,
    #[doc = "The named account, or every `auto` candidate, is signed out; the message has the login call."]
    AccountSignedOut,
    #[doc = "A run started on a limited account, or every `auto` candidate is limited; the message has the first reset."]
    AccountLimited,
    #[doc = "A run on another machine whose account has no live setup token, or whose record has no `[proxy]`: it runs on the main host only."]
    AccountLocalOnly,
    #[doc = "A run on an account on a machine whose forward to the token proxy is down, or whose shed speaks a protocol under 5."]
    NoProxy,
    #[doc = "An `install` method named a binary that is neither shed's own nor the tool the client named at `hello`; nothing changed."]
    NotOwnBinary,
    #[doc = "`install.find` or `install.stage`: the release has no `SHA256SUMS` (yet)."]
    NoRelease,
    #[doc = "A check of `install.stage`, `swap` or `back` failed; the message names it (`asset`, `download`, `checksum`, `version`) and the live binary is untouched."]
    Unstaged,
    #[doc = "shed's secret store refused: a file wider than 0600, a Keychain that did not answer in 5 s, or a shed with no Apple-issued signature on macOS; the message says which and never holds a value."]
    SecretStore,
    #[doc = "`run` or `exec` asked for a `sandbox` and that machine has no `srt` on the server's PATH; nothing ran."]
    SandboxMissing,
    #[doc = "A method only a local-socket client may call (`agents.install`) came over a machine link; nothing ran."]
    LocalOnly,
    #[doc = "`run` with `tools` named a server or CLI the agent cannot load on this host (the same list `tools.check` answers, one `kind name: why` each); nothing started."]
    ToolsMissing,
    #[doc = "The change is made, but the state file could not be written, so a crash can undo it until a later save lands. The same call again answers once it is saved."]
    NotSaved,
    #[doc = "The JSON is not a valid request."]
    InvalidRequest,
    #[doc = "No such method."]
    MethodNotFound,
    #[doc = "The parameters do not fit the method."]
    InvalidParams,
    #[doc = "The server failed (saving state, reading the process table)."]
    Internal,
    #[doc = "The line is not valid JSON."]
    Parse,
}

impl ErrorCode {
    /// Every code, in code order from -32000 down.
    pub const ALL: [Self; 31] = [Self::Version, Self::NoHello, Self::NoSuchTerminal, Self::NameTaken, Self::StillRunning, Self::SpawnFailed, Self::ReadOnly, Self::NoLink, Self::Io, Self::DraftHeld, Self::HandoverRefused, Self::Limit, Self::NoAccount, Self::AccountSetup, Self::AccountSignedOut, Self::AccountLimited, Self::AccountLocalOnly, Self::NoProxy, Self::NotOwnBinary, Self::NoRelease, Self::Unstaged, Self::SecretStore, Self::SandboxMissing, Self::LocalOnly, Self::ToolsMissing, Self::NotSaved, Self::InvalidRequest, Self::MethodNotFound, Self::InvalidParams, Self::Internal, Self::Parse];

    /// The numeric JSON-RPC code.
    #[must_use]
    pub fn code(self) -> i64 {
        match self {
            Self::Version => -32000,
            Self::NoHello => -32001,
            Self::NoSuchTerminal => -32002,
            Self::NameTaken => -32003,
            Self::StillRunning => -32004,
            Self::SpawnFailed => -32005,
            Self::ReadOnly => -32006,
            Self::NoLink => -32007,
            Self::Io => -32008,
            Self::DraftHeld => -32009,
            Self::HandoverRefused => -32010,
            Self::Limit => -32011,
            Self::NoAccount => -32012,
            Self::AccountSetup => -32013,
            Self::AccountSignedOut => -32014,
            Self::AccountLimited => -32015,
            Self::AccountLocalOnly => -32017,
            Self::NoProxy => -32018,
            Self::NotOwnBinary => -32019,
            Self::NoRelease => -32020,
            Self::Unstaged => -32021,
            Self::SecretStore => -32022,
            Self::SandboxMissing => -32023,
            Self::LocalOnly => -32024,
            Self::ToolsMissing => -32025,
            Self::NotSaved => -32026,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
            Self::Internal => -32603,
            Self::Parse => -32700,
        }
    }

    /// The name that starts the error message.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Version => "SHED_VERSION",
            Self::NoHello => "NO_HELLO",
            Self::NoSuchTerminal => "NO_SUCH_TERMINAL",
            Self::NameTaken => "NAME_TAKEN",
            Self::StillRunning => "STILL_RUNNING",
            Self::SpawnFailed => "SPAWN_FAILED",
            Self::ReadOnly => "READONLY",
            Self::NoLink => "NO_LINK",
            Self::Io => "IO",
            Self::DraftHeld => "DRAFT_HELD",
            Self::HandoverRefused => "HANDOVER_REFUSED",
            Self::Limit => "LIMIT",
            Self::NoAccount => "NO_ACCOUNT",
            Self::AccountSetup => "ACCOUNT_SETUP",
            Self::AccountSignedOut => "ACCOUNT_SIGNED_OUT",
            Self::AccountLimited => "ACCOUNT_LIMITED",
            Self::AccountLocalOnly => "ACCOUNT_LOCAL_ONLY",
            Self::NoProxy => "NO_PROXY",
            Self::NotOwnBinary => "NOT_OWN_BINARY",
            Self::NoRelease => "NO_RELEASE",
            Self::Unstaged => "UNSTAGED",
            Self::SecretStore => "SECRET_STORE",
            Self::SandboxMissing => "SANDBOX_MISSING",
            Self::LocalOnly => "LOCAL_ONLY",
            Self::ToolsMissing => "TOOLS_MISSING",
            Self::NotSaved => "NOT_SAVED",
            Self::InvalidRequest => "INVALID_REQUEST",
            Self::MethodNotFound => "NO_SUCH_METHOD",
            Self::InvalidParams => "INVALID_PARAMS",
            Self::Internal => "INTERNAL",
            Self::Parse => "PARSE",
        }
    }
}
