impl shed_record::Record for LoginShare {
    const NAME: &'static str = "LoginShare";
    const KEYS: &'static [&'static str] = &["link", "copy", "keychain_token", "deny"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "link", map),
            1 => shed_record::fill(&mut slots.0.1, "copy", map),
            2 => shed_record::fill(&mut slots.0.2, "keychain_token", map),
            3 => shed_record::fill(&mut slots.0.3, "deny", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            link: slots.0.0.unwrap_or(whole.link),
            copy: slots.0.1.unwrap_or(whole.copy),
            keychain_token: slots.0.2.unwrap_or(whole.keychain_token),
            deny: slots.0.3.unwrap_or(whole.deny),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("link", &self.link)?;
        to.serialize_field("copy", &self.copy)?;
        to.serialize_field("keychain_token", &self.keychain_token)?;
        to.serialize_field("deny", &self.deny)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(LoginShare: write, read);

impl shed_record::Record for ExecuteKeys {
    const NAME: &'static str = "ExecuteKeys";
    const KEYS: &'static [&'static str] = &["command_keys", "cwd_keys"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "command_keys", map),
            1 => shed_record::fill(&mut slots.0.1, "cwd_keys", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            command_keys: shed_record::need(slots.0.0, "command_keys")?,
            cwd_keys: shed_record::need(slots.0.1, "cwd_keys")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("command_keys", &self.command_keys)?;
        to.serialize_field("cwd_keys", &self.cwd_keys)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ExecuteKeys: write, read);

impl shed_record::Record for StaleLock {
    const NAME: &'static str = "StaleLock";
    const KEYS: &'static [&'static str] = &["file", "secs"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "file", map),
            1 => shed_record::fill(&mut slots.0.1, "secs", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            file: shed_record::need(slots.0.0, "file")?,
            secs: shed_record::need(slots.0.1, "secs")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("file", &self.file)?;
        to.serialize_field("secs", &self.secs)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(StaleLock: write, read);

impl shed_record::Unit for DriverKind {
    const NAME: &'static str = "DriverKind";
    const WIRE: &'static [&'static str] = &["acp", "stream"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Acp),
            1 => ::core::option::Option::Some(Self::Stream),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Acp => (0, "acp"),
            Self::Stream => (1, "stream"),
        }
    }
}
shed_record::codec!(DriverKind: write_unit, read_unit);

impl shed_record::Record for Stream {
    const NAME: &'static str = "Stream";
    const KEYS: &'static [&'static str] = &["wire", "command", "adapter", "launchers", "new", "resume", "model", "effort", "mcp", "policy", "meta", "tools", "plan"];
    const FIELDS: usize = 13;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<BTreeMap<String, Vec<String>>>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<BTreeMap<String, [String; 2]>>,
        ),
        (
            ::core::option::Option<Option<[String; 2]>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "wire", map),
            1 => shed_record::fill(&mut slots.0.1, "command", map),
            2 => shed_record::fill(&mut slots.0.2, "adapter", map),
            3 => shed_record::fill(&mut slots.0.3, "launchers", map),
            4 => shed_record::fill(&mut slots.0.4, "new", map),
            5 => shed_record::fill(&mut slots.0.5, "resume", map),
            6 => shed_record::fill(&mut slots.0.6, "model", map),
            7 => shed_record::fill(&mut slots.0.7, "effort", map),
            8 => shed_record::fill(&mut slots.0.8, "mcp", map),
            9 => shed_record::fill(&mut slots.0.9, "policy", map),
            10 => shed_record::fill(&mut slots.0.10, "meta", map),
            11 => shed_record::fill(&mut slots.0.11, "tools", map),
            12 => shed_record::fill(&mut slots.1.0, "plan", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            wire: slots.0.0.unwrap_or(whole.wire),
            command: slots.0.1.unwrap_or(whole.command),
            adapter: slots.0.2.unwrap_or(whole.adapter),
            launchers: slots.0.3.unwrap_or(whole.launchers),
            new: slots.0.4.unwrap_or(whole.new),
            resume: slots.0.5.unwrap_or(whole.resume),
            model: slots.0.6.unwrap_or(whole.model),
            effort: slots.0.7.unwrap_or(whole.effort),
            mcp: slots.0.8.unwrap_or(whole.mcp),
            policy: slots.0.9.unwrap_or(whole.policy),
            meta: slots.0.10.unwrap_or(whole.meta),
            tools: slots.0.11.unwrap_or(whole.tools),
            plan: slots.1.0.unwrap_or(whole.plan),
        })
    }

    fn count(&self) -> usize {
        13
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("wire", &self.wire)?;
        to.serialize_field("command", &self.command)?;
        to.serialize_field("adapter", &self.adapter)?;
        to.serialize_field("launchers", &self.launchers)?;
        to.serialize_field("new", &self.new)?;
        to.serialize_field("resume", &self.resume)?;
        to.serialize_field("model", &self.model)?;
        to.serialize_field("effort", &self.effort)?;
        to.serialize_field("mcp", &self.mcp)?;
        to.serialize_field("policy", &self.policy)?;
        to.serialize_field("meta", &self.meta)?;
        to.serialize_field("tools", &self.tools)?;
        to.serialize_field("plan", &self.plan)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Stream: write, read);

impl shed_record::Record for Cache {
    const NAME: &'static str = "Cache";
    const KEYS: &'static [&'static str] = &["plan", "api", "api_vars"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "plan", map),
            1 => shed_record::fill(&mut slots.0.1, "api", map),
            2 => shed_record::fill(&mut slots.0.2, "api_vars", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            plan: shed_record::need(slots.0.0, "plan")?,
            api: shed_record::need(slots.0.1, "api")?,
            api_vars: shed_record::need(slots.0.2, "api_vars")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("plan", &self.plan)?;
        to.serialize_field("api", &self.api)?;
        to.serialize_field("api_vars", &self.api_vars)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Cache: write, read);

impl shed_record::Record for Quota {
    const NAME: &'static str = "Quota";
    const KEYS: &'static [&'static str] = &["path", "input", "cache_read", "cache_write", "output"];
    const FIELDS: usize = 5;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "input", map),
            2 => shed_record::fill(&mut slots.0.2, "cache_read", map),
            3 => shed_record::fill(&mut slots.0.3, "cache_write", map),
            4 => shed_record::fill(&mut slots.0.4, "output", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            input: shed_record::need(slots.0.1, "input")?,
            cache_read: shed_record::need(slots.0.2, "cache_read")?,
            cache_write: shed_record::need(slots.0.3, "cache_write")?,
            output: shed_record::need(slots.0.4, "output")?,
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        to.serialize_field("input", &self.input)?;
        to.serialize_field("cache_read", &self.cache_read)?;
        to.serialize_field("cache_write", &self.cache_write)?;
        to.serialize_field("output", &self.output)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Quota: write, read);

impl shed_record::Record for ModelUsed {
    const NAME: &'static str = "ModelUsed";
    const KEYS: &'static [&'static str] = &["update", "path", "subagent", "ignore"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "update", map),
            1 => shed_record::fill(&mut slots.0.1, "path", map),
            2 => shed_record::fill(&mut slots.0.2, "subagent", map),
            3 => shed_record::fill(&mut slots.0.3, "ignore", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            update: slots.0.0.unwrap_or(whole.update),
            path: slots.0.1.unwrap_or(whole.path),
            subagent: slots.0.2.unwrap_or(whole.subagent),
            ignore: slots.0.3.unwrap_or(whole.ignore),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("update", &self.update)?;
        to.serialize_field("path", &self.path)?;
        to.serialize_field("subagent", &self.subagent)?;
        to.serialize_field("ignore", &self.ignore)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ModelUsed: write, read);

impl shed_record::Record for CommandOutput {
    const NAME: &'static str = "CommandOutput";
    const KEYS: &'static [&'static str] = &["pieces", "whole", "fenced", "exit_line"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "pieces", map),
            1 => shed_record::fill(&mut slots.0.1, "whole", map),
            2 => shed_record::fill(&mut slots.0.2, "fenced", map),
            3 => shed_record::fill(&mut slots.0.3, "exit_line", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            pieces: slots.0.0.unwrap_or(whole.pieces),
            whole: slots.0.1.unwrap_or(whole.whole),
            fenced: slots.0.2.unwrap_or(whole.fenced),
            exit_line: slots.0.3.unwrap_or(whole.exit_line),
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.exit_line.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("pieces", &self.pieces)?;
        to.serialize_field("whole", &self.whole)?;
        to.serialize_field("fenced", &self.fenced)?;
        if self.exit_line.is_some() {
            to.serialize_field("exit_line", &self.exit_line)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(CommandOutput: write, read);
