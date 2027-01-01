/// What shed knows about one agent, as data: a built-in file, overridden key by key, or added, by a file of
/// the same name in `<config>/providers/` (`docs/acp/provider-records.md`).
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", serde(default, deny_unknown_fields))]
pub struct Provider {
    #[doc = "the agent program's own name; a record whose `agent` is another record's runs on that record's accounts"]
    pub agent: String,
    #[doc = "text in a line of a turn's or a session's error that says the login expired; not looked for in a reply, which may only quote it"]
    pub auth_errors: Vec<String>,
    #[doc = "text in a line that says the login expired, in a reply as well as in an error: only for an agent that reports the failure as its reply"]
    pub auth_failures: Vec<String>,
    #[doc = "the balance probe: the API's `url`, the `auth` header (`{token}` stands for the key), the keys and indexes down to the answer's `currency` and `total`, and how long a reading is `fresh`. See [Balance](../accounts/balance.md)"]
    #[cfg_attr(false, null)]
    pub balance: Option<Box<shed_proto_accounts::BalanceProbe>>,
    #[doc = "`plan` and `api`, the prompt cache's lifetime in seconds on each login, and `api_vars`, the variables that mean an API key; see [Prompt cache](prompt-cache.md)"]
    #[cfg_attr(false, null)]
    pub cache: Option<crate::Cache>,
    #[doc = "with `caller = true` a lane's adapter or stream driver starts with `caller_var` set to `shed`, or to the record's `env` value for it, a run's own `--env` winning over both; off, shed sets nothing and the adapter's own value stands"]
    pub caller: bool,
    #[doc = "the variable that names the program calling the agent"]
    #[cfg_attr(false, null)]
    pub caller_var: Option<String>,
    #[doc = "how its tool calls read: the title of an MCP call (`mcp`, as `<before>{server}<between>{tool}`), whether a command is its title (`run_title`) and whether its calls name their subject reliably (`subjects`); see [Session setup](session-setup.md)"]
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Option::is_none"))]
    pub calls: Option<crate::Calls>,
    #[doc = "what a session of the agent can do where its driver does not say: each flag of a session's `capabilities` in [the protocol](../protocol.md#events), `true` or `false`, a flag left out unknown; a stream session takes them as they are, an ACP session's handshake overrides each it states"]
    pub capabilities: shed_proto_acp::Capabilities,
    #[doc = "how the agent gives what a command printed: the `_meta` keys whose `data` is the next of the `pieces` or the `whole` so far, whether its `content` text is `fenced` as Markdown code, and the words of the `exit_line` it puts above a failed command's output itself. Without it, the output is the `content` text of the call's last update; see [A command's output](command-output.md)"]
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Option::is_none"))]
    pub command_output: Option<crate::CommandOutput>,
    #[doc = "the variable that points the agent at its config folder, where its login lives"]
    #[cfg_attr(false, null)]
    pub config_dir_var: Option<String>,
    #[doc = "the drift check: the credentials `file` in the config folder, the `default_dir` under the home folder, the keychain `service` for `default` and the `folder_hash` digits of the folder path's sha256 a named folder's service ends in, the `keychain` command that prints an item (`{service}`) and the exit status it gives when the item is `missing`. Without it, no drift check; see [Drift](../accounts/drift.md)"]
    #[cfg_attr(false, null)]
    pub credentials: Option<shed_proto_accounts::CredentialsRecord>,
    #[doc = "the CLI's own config folder, `~/` for home: where `default`'s sessions are copied from, never to; see [Persona folders](persona-folders.md)"]
    #[cfg_attr(false, null)]
    pub default_folder: Option<String>,
    #[doc = "which driver runs its lanes: `acp` (its ACP adapter) or `stream` (its own JSON-lines mode)"]
    pub driver: crate::DriverKind,
    #[doc = "the adapter's arguments that set the effort, `{effort}` standing for the level"]
    pub effort_args: Vec<String>,
    #[doc = "the effort levels it takes"]
    pub efforts: Vec<String>,
    #[doc = "variables its logins, status checks and runs on an account get"]
    pub env: std::collections::BTreeMap<String, String>,
    #[doc = "`command_keys` and `cwd_keys`, the `rawInput` keys of an `execute` tool call that carry its shell command and its working folder, in the order a client tries them; each list needs one key or more, none empty, and a user file's `[execute]` replaces both lists"]
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Option::is_none"))]
    pub execute: Option<crate::ExecuteKeys>,
    #[doc = "the icon a client shows for the agent, over the registry's, passed on as written: a URL, a data URI or a file path"]
    #[cfg_attr(false, null)]
    pub icon: Option<String>,
    #[doc = "the ACP agent id; a record without one takes its file's name"]
    pub id: String,
    #[doc = "the command that installs the program"]
    #[cfg_attr(false, null)]
    pub install: Option<String>,
    #[doc = "text in a line that says a usage limit was hit: anywhere in an error's, but at the start of a reply's last line, after \"You've\" or \"You have\" if it has one"]
    pub limit: Vec<String>,
    #[doc = "text in a turn's error, such as a code in its data at any depth, that says a usage limit was hit; not looked for in a reply. `agents` leaves it out for a client on protocol 13 or older, which refuses a record with a key it does not know"]
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Option::is_none"))]
    pub limit_errors: Option<Vec<String>>,
    #[doc = "the agent's own command to sign in"]
    #[cfg_attr(false, null)]
    pub login: Option<String>,
    #[doc = "the sign-in a persona's config folder takes from `default_folder`; see [Persona folders](persona-folders.md)"]
    #[cfg_attr(false, null)]
    pub login_share: Option<crate::LoginShare>,
    #[doc = "the agent's own command to sign out"]
    #[cfg_attr(false, null)]
    pub logout: Option<String>,
    #[doc = "the adapter's arguments that set the model, `{model}` standing for the pick"]
    pub model_args: Vec<String>,
    #[doc = "the variable that sets the model, where the adapter takes one"]
    #[cfg_attr(false, null)]
    pub model_env: Option<String>,
    #[doc = "where the agent names the model that wrote a reply: the `update` kind (`sessionUpdate`) and the `path` of keys from its `_meta` down to the id, the `subagent` path only a subagent's update has, and the ids to `ignore`, which sign what the agent program writes itself. Without it, a session has no `model_used`; see [The model that answered](model-used.md)"]
    #[cfg_attr(false, null)]
    pub model_used: Option<crate::ModelUsed>,
    #[doc = "the models a start may name, `[id, name]` pairs"]
    pub models: Vec<[String; 2]>,
    #[doc = "the name a client shows for the agent, over the registry's"]
    #[cfg_attr(false, null)]
    pub name: Option<String>,
    #[doc = "the price per million tokens (`currency`, `input`, `cache_read`, `cache_write`, `output`), for an API-key account's cost when the agent reports none; see [Spend](../accounts/spend.md)"]
    #[cfg_attr(false, null)]
    pub price: Option<Box<Price>>,
    #[doc = "the upstream, allowed `paths`, run variables (`base_url_var`, `key_var`), `auth` header, `append`/`strip` headers, `mode`, `[proxy.oauth]` interactive OAuth refresh, and `[proxy.vm]` throwaway VM bootstrap"]
    #[cfg_attr(false, null)]
    pub proxy: Option<shed_proto_accounts::ProxyRecord>,
    #[doc = "`path`, the keys from a prompt response's `_meta` down to the turn's counters, and the `input`, `cache_read`, `cache_write` and `output` keys in it; see [Run one](run.md)"]
    #[cfg_attr(false, null)]
    pub quota: Option<crate::Quota>,
    #[doc = "the login finished on another device: its `command` (the record's `login` when unset), the text the sign-in `link` starts with, the `code` text on the line above a one-time code the link's page asks for, and the `answer`: `paste` (typed into the login), `callback` (a localhost address, fetched on the host) or `none` (the login finishes by itself). See [Remote login](../accounts/remote-login.md)"]
    #[cfg_attr(false, null)]
    pub remote_login: Option<shed_proto_accounts::RemoteLogin>,
    #[doc = "markers in a limit line, or in any line of an error with one of `limit_errors`, that the reset time follows; one that ends in \"in\" gives a span, such as `in 2h 5m`"]
    pub resets: Vec<String>,
    #[doc = "what it needs inside a sandbox"]
    #[cfg_attr(false, null)]
    pub sandbox: Option<Box<shed_proto_acp::SandboxNeeds>>,
    #[doc = "variables, besides `[cache] api_vars`, a run on an account never inherits"]
    pub scrub: Vec<String>,
    #[doc = "how a session is set up: where the brief goes (`brief`), the constants that hide the personal setup (`hide`), the tool list (`tools`) and each built-in's switch (`builtins`), what makes it ask (`ask`) and where an app's settings go (`settings`); each absence is a gap `Provider::session` reports; see [Session setup](session-setup.md)"]
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Option::is_none"))]
    pub session: Option<crate::Session>,
    #[doc = "where a session's transcript lives in the config folder; `{session}` is its id"]
    pub session_files: Vec<String>,
    #[doc = "the variable that names its settings"]
    #[cfg_attr(false, null)]
    pub settings_var: Option<String>,
    #[doc = "the entries of the config folder that are a setup (instructions, settings, hooks, skills), not a login"]
    pub setup_files: Vec<String>,
    #[doc = "paths under `setup_files` the agent writes itself (Claude: `<setup>/skills/synced`, `<setup>/plugins/synced`, `<setup>/plugins/store`, `<setup>/plugins/.last_inuse_sweep`); a `setup_files` folder holding only these is no setup"]
    pub setup_ignore: Vec<String>,
    #[doc = "a lock a killed agent leaves in its config folder: its `file` and the `secs` after which an empty one unchanged is stale, cleared before a start"]
    #[cfg_attr(false, null)]
    pub stale_lock: Option<crate::StaleLock>,
    #[doc = "the agent's own command to print who is signed in"]
    #[cfg_attr(false, null)]
    pub status: Option<String>,
    #[doc = "how to read `status`: its `format` (`json`), the `signed_in` key whose `true` means signed in, the `who` keys (the first one set wins) and the `how` key (how it signed in); see [Reading the status](../accounts/status-read.md)"]
    #[cfg_attr(false, null)]
    pub status_read: Option<shed_proto_accounts::StatusRead>,
    #[doc = "the stream driver's data, the agent's own JSON-lines mode, with its `model` and `effort` arguments (`Provider::pick` places a model and an effort for the driver that runs)"]
    #[cfg_attr(false, null)]
    pub stream: Option<crate::Stream>,
    #[doc = "the setup-token command, the token's `prefix` and how many `days` it is good for"]
    #[cfg_attr(false, null)]
    pub token: Option<shed_proto_accounts::TokenSetup>,
    #[doc = "the variable that carries a login token"]
    #[cfg_attr(false, null)]
    pub token_var: Option<String>,
    #[doc = "the usage probe: its `command`, `env` and `unset`, how long a reading is `fresh` and how long a limit is `hold`, and one `[[usage.windows]]` per window: its `id`, the `line` it starts with, the `used` marker after the percentage and the `resets` marker before the reset time. See [Usage limits](../accounts/limits.md)"]
    #[cfg_attr(false, null)]
    pub usage: Option<shed_proto_accounts::UsageProbe>,
}

impl shed_record::Record for Provider {
    const NAME: &'static str = "Provider";
    const KEYS: &'static [&'static str] = &["agent", "auth_errors", "auth_failures", "balance", "cache", "caller", "caller_var", "calls", "capabilities", "command_output", "config_dir_var", "credentials", "default_folder", "driver", "effort_args", "efforts", "env", "execute", "icon", "id", "install", "limit", "limit_errors", "login", "login_share", "logout", "model_args", "model_env", "model_used", "models", "name", "price", "proxy", "quota", "remote_login", "resets", "sandbox", "scrub", "session", "session_files", "settings_var", "setup_files", "setup_ignore", "stale_lock", "status", "status_read", "stream", "token", "token_var", "usage"];
    const FIELDS: usize = 50;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<Box<shed_proto_accounts::BalanceProbe>>>,
            ::core::option::Option<Option<crate::Cache>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<crate::Calls>>,
            ::core::option::Option<shed_proto_acp::Capabilities>,
            ::core::option::Option<Option<crate::CommandOutput>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<shed_proto_accounts::CredentialsRecord>>,
        ),
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<crate::DriverKind>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<std::collections::BTreeMap<String, String>>,
            ::core::option::Option<Option<crate::ExecuteKeys>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<Vec<String>>>,
            ::core::option::Option<Option<String>>,
        ),
        (
            ::core::option::Option<Option<crate::LoginShare>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<crate::ModelUsed>>,
            ::core::option::Option<Vec<[String; 2]>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Box<Price>>>,
            ::core::option::Option<Option<shed_proto_accounts::ProxyRecord>>,
            ::core::option::Option<Option<crate::Quota>>,
            ::core::option::Option<Option<shed_proto_accounts::RemoteLogin>>,
            ::core::option::Option<Vec<String>>,
        ),
        (
            ::core::option::Option<Option<Box<shed_proto_acp::SandboxNeeds>>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<crate::Session>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<crate::StaleLock>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<shed_proto_accounts::StatusRead>>,
            ::core::option::Option<Option<crate::Stream>>,
            ::core::option::Option<Option<shed_proto_accounts::TokenSetup>>,
        ),
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<shed_proto_accounts::UsageProbe>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "agent", map),
            1 => shed_record::fill(&mut slots.0.1, "auth_errors", map),
            2 => shed_record::fill(&mut slots.0.2, "auth_failures", map),
            3 => shed_record::fill(&mut slots.0.3, "balance", map),
            4 => shed_record::fill(&mut slots.0.4, "cache", map),
            5 => shed_record::fill(&mut slots.0.5, "caller", map),
            6 => shed_record::fill(&mut slots.0.6, "caller_var", map),
            7 => shed_record::fill(&mut slots.0.7, "calls", map),
            8 => shed_record::fill(&mut slots.0.8, "capabilities", map),
            9 => shed_record::fill(&mut slots.0.9, "command_output", map),
            10 => shed_record::fill(&mut slots.0.10, "config_dir_var", map),
            11 => shed_record::fill(&mut slots.0.11, "credentials", map),
            12 => shed_record::fill(&mut slots.1.0, "default_folder", map),
            13 => shed_record::fill(&mut slots.1.1, "driver", map),
            14 => shed_record::fill(&mut slots.1.2, "effort_args", map),
            15 => shed_record::fill(&mut slots.1.3, "efforts", map),
            16 => shed_record::fill(&mut slots.1.4, "env", map),
            17 => shed_record::fill(&mut slots.1.5, "execute", map),
            18 => shed_record::fill(&mut slots.1.6, "icon", map),
            19 => shed_record::fill(&mut slots.1.7, "id", map),
            20 => shed_record::fill(&mut slots.1.8, "install", map),
            21 => shed_record::fill(&mut slots.1.9, "limit", map),
            22 => shed_record::fill(&mut slots.1.10, "limit_errors", map),
            23 => shed_record::fill(&mut slots.1.11, "login", map),
            24 => shed_record::fill(&mut slots.2.0, "login_share", map),
            25 => shed_record::fill(&mut slots.2.1, "logout", map),
            26 => shed_record::fill(&mut slots.2.2, "model_args", map),
            27 => shed_record::fill(&mut slots.2.3, "model_env", map),
            28 => shed_record::fill(&mut slots.2.4, "model_used", map),
            29 => shed_record::fill(&mut slots.2.5, "models", map),
            30 => shed_record::fill(&mut slots.2.6, "name", map),
            31 => shed_record::fill(&mut slots.2.7, "price", map),
            32 => shed_record::fill(&mut slots.2.8, "proxy", map),
            33 => shed_record::fill(&mut slots.2.9, "quota", map),
            34 => shed_record::fill(&mut slots.2.10, "remote_login", map),
            35 => shed_record::fill(&mut slots.2.11, "resets", map),
            36 => shed_record::fill(&mut slots.3.0, "sandbox", map),
            37 => shed_record::fill(&mut slots.3.1, "scrub", map),
            38 => shed_record::fill(&mut slots.3.2, "session", map),
            39 => shed_record::fill(&mut slots.3.3, "session_files", map),
            40 => shed_record::fill(&mut slots.3.4, "settings_var", map),
            41 => shed_record::fill(&mut slots.3.5, "setup_files", map),
            42 => shed_record::fill(&mut slots.3.6, "setup_ignore", map),
            43 => shed_record::fill(&mut slots.3.7, "stale_lock", map),
            44 => shed_record::fill(&mut slots.3.8, "status", map),
            45 => shed_record::fill(&mut slots.3.9, "status_read", map),
            46 => shed_record::fill(&mut slots.3.10, "stream", map),
            47 => shed_record::fill(&mut slots.3.11, "token", map),
            48 => shed_record::fill(&mut slots.4.0, "token_var", map),
            49 => shed_record::fill(&mut slots.4.1, "usage", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            agent: slots.0.0.unwrap_or(whole.agent),
            auth_errors: slots.0.1.unwrap_or(whole.auth_errors),
            auth_failures: slots.0.2.unwrap_or(whole.auth_failures),
            balance: slots.0.3.unwrap_or(whole.balance),
            cache: slots.0.4.unwrap_or(whole.cache),
            caller: slots.0.5.unwrap_or(whole.caller),
            caller_var: slots.0.6.unwrap_or(whole.caller_var),
            calls: slots.0.7.unwrap_or(whole.calls),
            capabilities: slots.0.8.unwrap_or(whole.capabilities),
            command_output: slots.0.9.unwrap_or(whole.command_output),
            config_dir_var: slots.0.10.unwrap_or(whole.config_dir_var),
            credentials: slots.0.11.unwrap_or(whole.credentials),
            default_folder: slots.1.0.unwrap_or(whole.default_folder),
            driver: slots.1.1.unwrap_or(whole.driver),
            effort_args: slots.1.2.unwrap_or(whole.effort_args),
            efforts: slots.1.3.unwrap_or(whole.efforts),
            env: slots.1.4.unwrap_or(whole.env),
            execute: slots.1.5.unwrap_or(whole.execute),
            icon: slots.1.6.unwrap_or(whole.icon),
            id: slots.1.7.unwrap_or(whole.id),
            install: slots.1.8.unwrap_or(whole.install),
            limit: slots.1.9.unwrap_or(whole.limit),
            limit_errors: slots.1.10.unwrap_or(whole.limit_errors),
            login: slots.1.11.unwrap_or(whole.login),
            login_share: slots.2.0.unwrap_or(whole.login_share),
            logout: slots.2.1.unwrap_or(whole.logout),
            model_args: slots.2.2.unwrap_or(whole.model_args),
            model_env: slots.2.3.unwrap_or(whole.model_env),
            model_used: slots.2.4.unwrap_or(whole.model_used),
            models: slots.2.5.unwrap_or(whole.models),
            name: slots.2.6.unwrap_or(whole.name),
            price: slots.2.7.unwrap_or(whole.price),
            proxy: slots.2.8.unwrap_or(whole.proxy),
            quota: slots.2.9.unwrap_or(whole.quota),
            remote_login: slots.2.10.unwrap_or(whole.remote_login),
            resets: slots.2.11.unwrap_or(whole.resets),
            sandbox: slots.3.0.unwrap_or(whole.sandbox),
            scrub: slots.3.1.unwrap_or(whole.scrub),
            session: slots.3.2.unwrap_or(whole.session),
            session_files: slots.3.3.unwrap_or(whole.session_files),
            settings_var: slots.3.4.unwrap_or(whole.settings_var),
            setup_files: slots.3.5.unwrap_or(whole.setup_files),
            setup_ignore: slots.3.6.unwrap_or(whole.setup_ignore),
            stale_lock: slots.3.7.unwrap_or(whole.stale_lock),
            status: slots.3.8.unwrap_or(whole.status),
            status_read: slots.3.9.unwrap_or(whole.status_read),
            stream: slots.3.10.unwrap_or(whole.stream),
            token: slots.3.11.unwrap_or(whole.token),
            token_var: slots.4.0.unwrap_or(whole.token_var),
            usage: slots.4.1.unwrap_or(whole.usage),
        })
    }

    fn count(&self) -> usize {
        45
            + usize::from(self.calls.is_some())
            + usize::from(self.command_output.is_some())
            + usize::from(self.execute.is_some())
            + usize::from(self.limit_errors.is_some())
            + usize::from(self.session.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("agent", &self.agent)?;
        to.serialize_field("auth_errors", &self.auth_errors)?;
        to.serialize_field("auth_failures", &self.auth_failures)?;
        to.serialize_field("balance", &self.balance)?;
        to.serialize_field("cache", &self.cache)?;
        to.serialize_field("caller", &self.caller)?;
        to.serialize_field("caller_var", &self.caller_var)?;
        if self.calls.is_some() {
            to.serialize_field("calls", &self.calls)?;
        }
        to.serialize_field("capabilities", &self.capabilities)?;
        if self.command_output.is_some() {
            to.serialize_field("command_output", &self.command_output)?;
        }
        to.serialize_field("config_dir_var", &self.config_dir_var)?;
        to.serialize_field("credentials", &self.credentials)?;
        to.serialize_field("default_folder", &self.default_folder)?;
        to.serialize_field("driver", &self.driver)?;
        to.serialize_field("effort_args", &self.effort_args)?;
        to.serialize_field("efforts", &self.efforts)?;
        to.serialize_field("env", &self.env)?;
        if self.execute.is_some() {
            to.serialize_field("execute", &self.execute)?;
        }
        to.serialize_field("icon", &self.icon)?;
        to.serialize_field("id", &self.id)?;
        to.serialize_field("install", &self.install)?;
        to.serialize_field("limit", &self.limit)?;
        if self.limit_errors.is_some() {
            to.serialize_field("limit_errors", &self.limit_errors)?;
        }
        to.serialize_field("login", &self.login)?;
        to.serialize_field("login_share", &self.login_share)?;
        to.serialize_field("logout", &self.logout)?;
        to.serialize_field("model_args", &self.model_args)?;
        to.serialize_field("model_env", &self.model_env)?;
        to.serialize_field("model_used", &self.model_used)?;
        to.serialize_field("models", &self.models)?;
        to.serialize_field("name", &self.name)?;
        to.serialize_field("price", &self.price)?;
        to.serialize_field("proxy", &self.proxy)?;
        to.serialize_field("quota", &self.quota)?;
        to.serialize_field("remote_login", &self.remote_login)?;
        to.serialize_field("resets", &self.resets)?;
        to.serialize_field("sandbox", &self.sandbox)?;
        to.serialize_field("scrub", &self.scrub)?;
        if self.session.is_some() {
            to.serialize_field("session", &self.session)?;
        }
        to.serialize_field("session_files", &self.session_files)?;
        to.serialize_field("settings_var", &self.settings_var)?;
        to.serialize_field("setup_files", &self.setup_files)?;
        to.serialize_field("setup_ignore", &self.setup_ignore)?;
        to.serialize_field("stale_lock", &self.stale_lock)?;
        to.serialize_field("status", &self.status)?;
        to.serialize_field("status_read", &self.status_read)?;
        to.serialize_field("stream", &self.stream)?;
        to.serialize_field("token", &self.token)?;
        to.serialize_field("token_var", &self.token_var)?;
        to.serialize_field("usage", &self.usage)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Provider: write, read);
