use thiserror::Error;

/// Errors returned by cloud VM provisioning, sync, concurrency enforcement, and bridge setup.
#[derive(Debug, Error)]
pub enum CloudError {
    #[error("{provider} {command} failed: {message}")]
    Refusal {
        provider: String,
        command: String,
        code: Option<String>,
        message: String,
    },
    #[error("{in_use} cloud machine(s) in use, limit is {limit}")]
    MachineLimit { in_use: usize, limit: usize },
    #[error("cloud machine already active for {0}")]
    AlreadyActive(String),
    #[error("`{0}` is not a valid cloud machine key")]
    InvalidKey(String),
    #[error("unknown cloud provider `{0}`")]
    UnknownProvider(String),
    #[error("the local worktree has uncommitted changes")]
    DirtyWorktree,
    #[error("the cloud lane's commits are kept at {reference}, not on the branch: {why}")]
    Kept { reference: String, why: String },
    #[error(
        "{name} vanished before its last copy: any work after commit {since} did not come back"
    )]
    Vanished { name: String, since: String },
    #[error("{0}")]
    Shared(String),
    #[error("{0}")]
    Setup(String),
    #[error("{0}")]
    SetupFailed(String),
    #[error("the cloud machine has no `{0}`, the program its agent starts with")]
    NoProgram(String),
    #[error("the cloud machine is gone")]
    Lost,
    #[error("unsafe workspace path: {0}")]
    UnsafePath(String),
    #[error("{command} failed: {message}")]
    CommandFailed { command: String, message: String },
    #[error("{program} did not run: {message}")]
    NotRun { program: String, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Other(String),
}

impl CloudError {
    pub(crate) fn other(why: &str) -> Self {
        Self::Other(why.to_owned())
    }

    pub(crate) fn failed(program: &str, args: &[&str], message: impl Into<String>) -> Self {
        let verb = args.first().copied().unwrap_or_default();
        Self::CommandFailed {
            command: format!("{program} {verb}"),
            message: message.into(),
        }
    }

    /// Whether this error indicates the VM was not found at the provider.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        match self {
            Self::Vanished { .. } => true,
            Self::Refusal { code, .. } => code.as_deref() == Some("not_found"),
            _ => false,
        }
    }

    /// Whether the provider turned the request down, rather than leaving open what became of it.
    #[must_use]
    pub fn is_definite(&self) -> bool {
        const UNCLEAR: [&str; 6] = [
            "timeout",
            "timed_out",
            "network",
            "internal",
            "unavailable",
            "unknown",
        ];
        match self {
            Self::NotRun { .. } => true,
            Self::Refusal {
                code: Some(code), ..
            } => !UNCLEAR.iter().any(|u| code.contains(u)),
            _ => false,
        }
    }
}
