impl shed_record::Record for Reported {
    const NAME: &'static str = "Reported";
    const KEYS: &'static [&'static str] = &["state", "note", "state_source", "from", "id", "kind", "progress", "app", "title", "msg", "children"];
    const FIELDS: usize = 11;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<u8>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<ChildProc>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "state", map),
            1 => shed_record::fill(&mut slots.0.1, "note", map),
            2 => shed_record::fill(&mut slots.0.2, "state_source", map),
            3 => shed_record::fill(&mut slots.0.3, "from", map),
            4 => shed_record::fill(&mut slots.0.4, "id", map),
            5 => shed_record::fill(&mut slots.0.5, "kind", map),
            6 => shed_record::fill(&mut slots.0.6, "progress", map),
            7 => shed_record::fill(&mut slots.0.7, "app", map),
            8 => shed_record::fill(&mut slots.0.8, "title", map),
            9 => shed_record::fill(&mut slots.0.9, "msg", map),
            10 => shed_record::fill(&mut slots.0.10, "children", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            state: shed_record::need(slots.0.0, "state")?,
            note: shed_record::need(slots.0.1, "note")?,
            state_source: shed_record::need(slots.0.2, "state_source")?,
            from: shed_record::need(slots.0.3, "from")?,
            id: shed_record::need(slots.0.4, "id")?,
            kind: shed_record::need(slots.0.5, "kind")?,
            progress: shed_record::need(slots.0.6, "progress")?,
            app: shed_record::need(slots.0.7, "app")?,
            title: shed_record::need(slots.0.8, "title")?,
            msg: shed_record::need(slots.0.9, "msg")?,
            children: slots.0.10.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.note.is_some())
            + usize::from(self.state_source.is_some())
            + usize::from(self.from.is_some())
            + usize::from(self.id.is_some())
            + usize::from(self.kind.is_some())
            + usize::from(self.progress.is_some())
            + usize::from(self.app.is_some())
            + usize::from(self.title.is_some())
            + usize::from(self.msg.is_some())
            + usize::from(!Vec::is_empty(&self.children))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("state", &self.state)?;
        if self.note.is_some() {
            to.serialize_field("note", &self.note)?;
        }
        if self.state_source.is_some() {
            to.serialize_field("state_source", &self.state_source)?;
        }
        if self.from.is_some() {
            to.serialize_field("from", &self.from)?;
        }
        if self.id.is_some() {
            to.serialize_field("id", &self.id)?;
        }
        if self.kind.is_some() {
            to.serialize_field("kind", &self.kind)?;
        }
        if self.progress.is_some() {
            to.serialize_field("progress", &self.progress)?;
        }
        if self.app.is_some() {
            to.serialize_field("app", &self.app)?;
        }
        if self.title.is_some() {
            to.serialize_field("title", &self.title)?;
        }
        if self.msg.is_some() {
            to.serialize_field("msg", &self.msg)?;
        }
        if !Vec::is_empty(&self.children) {
            to.serialize_field("children", &self.children)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Reported: write, read);

impl shed_record::Record for ChildProc {
    const NAME: &'static str = "ChildProc";
    const KEYS: &'static [&'static str] = &["pid", "ppid", "elapsed_s", "command"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<i32>,
            ::core::option::Option<i32>,
            ::core::option::Option<u64>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "pid", map),
            1 => shed_record::fill(&mut slots.0.1, "ppid", map),
            2 => shed_record::fill(&mut slots.0.2, "elapsed_s", map),
            3 => shed_record::fill(&mut slots.0.3, "command", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            pid: shed_record::need(slots.0.0, "pid")?,
            ppid: shed_record::need(slots.0.1, "ppid")?,
            elapsed_s: shed_record::need(slots.0.2, "elapsed_s")?,
            command: shed_record::need(slots.0.3, "command")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("pid", &self.pid)?;
        to.serialize_field("ppid", &self.ppid)?;
        to.serialize_field("elapsed_s", &self.elapsed_s)?;
        to.serialize_field("command", &self.command)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ChildProc: write, read);

impl shed_record::Record for Resources {
    const NAME: &'static str = "Resources";
    const KEYS: &'static [&'static str] = &["rss_mb", "cpu_pct", "agent_mb", "work_mb"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "rss_mb", map),
            1 => shed_record::fill(&mut slots.0.1, "cpu_pct", map),
            2 => shed_record::fill(&mut slots.0.2, "agent_mb", map),
            3 => shed_record::fill(&mut slots.0.3, "work_mb", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            rss_mb: shed_record::need(slots.0.0, "rss_mb")?,
            cpu_pct: shed_record::need(slots.0.1, "cpu_pct")?,
            agent_mb: shed_record::need(slots.0.2, "agent_mb")?,
            work_mb: shed_record::need(slots.0.3, "work_mb")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.agent_mb.is_some())
            + usize::from(self.work_mb.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("rss_mb", &self.rss_mb)?;
        to.serialize_field("cpu_pct", &self.cpu_pct)?;
        if self.agent_mb.is_some() {
            to.serialize_field("agent_mb", &self.agent_mb)?;
        }
        if self.work_mb.is_some() {
            to.serialize_field("work_mb", &self.work_mb)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Resources: write, read);

impl shed_record::Record for TerminalInfo {
    const NAME: &'static str = "TerminalInfo";
    const KEYS: &'static [&'static str] = &["name", "id", "labels", "cwd", "cmd", "keep", "flow", "exit", "pid", "reported", "records", "idle_after", "resources", "acp", "session", "parent", "mem_max_mb", "redacted", "account", "auto", "sandboxed", "source", "cloud"];
    const FIELDS: usize = 23;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<PathBuf>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Flow<Life>>,
            ::core::option::Option<Option<i32>>,
            ::core::option::Option<Option<i32>>,
            ::core::option::Option<Option<Reported>>,
            ::core::option::Option<Vec<Reported>>,
            ::core::option::Option<Option<u64>>,
        ),
        (
            ::core::option::Option<Option<Resources>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<AcpSession>>,
            ::core::option::Option<Option<Parent>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<crate::CloudInfo>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "id", map),
            2 => shed_record::fill(&mut slots.0.2, "labels", map),
            3 => shed_record::fill(&mut slots.0.3, "cwd", map),
            4 => shed_record::fill(&mut slots.0.4, "cmd", map),
            5 => shed_record::fill(&mut slots.0.5, "keep", map),
            6 => shed_record::fill(&mut slots.0.6, "flow", map),
            7 => shed_record::fill(&mut slots.0.7, "exit", map),
            8 => shed_record::fill(&mut slots.0.8, "pid", map),
            9 => shed_record::fill(&mut slots.0.9, "reported", map),
            10 => shed_record::fill(&mut slots.0.10, "records", map),
            11 => shed_record::fill(&mut slots.0.11, "idle_after", map),
            12 => shed_record::fill(&mut slots.1.0, "resources", map),
            13 => shed_record::fill(&mut slots.1.1, "acp", map),
            14 => shed_record::fill(&mut slots.1.2, "session", map),
            15 => shed_record::fill(&mut slots.1.3, "parent", map),
            16 => shed_record::fill(&mut slots.1.4, "mem_max_mb", map),
            17 => shed_record::fill(&mut slots.1.5, "redacted", map),
            18 => shed_record::fill(&mut slots.1.6, "account", map),
            19 => shed_record::fill(&mut slots.1.7, "auto", map),
            20 => shed_record::fill(&mut slots.1.8, "sandboxed", map),
            21 => shed_record::fill(&mut slots.1.9, "source", map),
            22 => shed_record::fill(&mut slots.1.10, "cloud", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            id: slots.0.1.unwrap_or_default(),
            labels: shed_record::need(slots.0.2, "labels")?,
            cwd: shed_record::need(slots.0.3, "cwd")?,
            cmd: shed_record::need(slots.0.4, "cmd")?,
            keep: shed_record::need(slots.0.5, "keep")?,
            flow: slots.0.6.unwrap_or_else(crate::life::free),
            exit: shed_record::need(slots.0.7, "exit")?,
            pid: shed_record::need(slots.0.8, "pid")?,
            reported: shed_record::need(slots.0.9, "reported")?,
            records: slots.0.10.unwrap_or_default(),
            idle_after: shed_record::need(slots.0.11, "idle_after")?,
            resources: shed_record::need(slots.1.0, "resources")?,
            acp: shed_record::need(slots.1.1, "acp")?,
            session: shed_record::need(slots.1.2, "session")?,
            parent: shed_record::need(slots.1.3, "parent")?,
            mem_max_mb: shed_record::need(slots.1.4, "mem_max_mb")?,
            redacted: slots.1.5.unwrap_or_default(),
            account: shed_record::need(slots.1.6, "account")?,
            auto: slots.1.7.unwrap_or_default(),
            sandboxed: slots.1.8.unwrap_or_default(),
            source: shed_record::need(slots.1.9, "source")?,
            cloud: shed_record::need(slots.1.10, "cloud")?,
        })
    }

    fn count(&self) -> usize {
        8
            + usize::from(!String::is_empty(&self.id))
            + usize::from(self.reported.is_some())
            + usize::from(!Vec::is_empty(&self.records))
            + usize::from(self.idle_after.is_some())
            + usize::from(self.resources.is_some())
            + usize::from(self.acp.is_some())
            + usize::from(self.session.is_some())
            + usize::from(self.parent.is_some())
            + usize::from(self.mem_max_mb.is_some())
            + usize::from(!std::ops::Not::not(&self.redacted))
            + usize::from(self.account.is_some())
            + usize::from(!std::ops::Not::not(&self.auto))
            + usize::from(!std::ops::Not::not(&self.sandboxed))
            + usize::from(self.source.is_some())
            + usize::from(self.cloud.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if !String::is_empty(&self.id) {
            to.serialize_field("id", &self.id)?;
        }
        to.serialize_field("labels", &self.labels)?;
        to.serialize_field("cwd", &self.cwd)?;
        to.serialize_field("cmd", &self.cmd)?;
        to.serialize_field("keep", &self.keep)?;
        to.serialize_field("flow", &self.flow)?;
        to.serialize_field("exit", &self.exit)?;
        to.serialize_field("pid", &self.pid)?;
        if self.reported.is_some() {
            to.serialize_field("reported", &self.reported)?;
        }
        if !Vec::is_empty(&self.records) {
            to.serialize_field("records", &self.records)?;
        }
        if self.idle_after.is_some() {
            to.serialize_field("idle_after", &self.idle_after)?;
        }
        if self.resources.is_some() {
            to.serialize_field("resources", &self.resources)?;
        }
        if self.acp.is_some() {
            to.serialize_field("acp", &self.acp)?;
        }
        if self.session.is_some() {
            to.serialize_field("session", &self.session)?;
        }
        if self.parent.is_some() {
            to.serialize_field("parent", &self.parent)?;
        }
        if self.mem_max_mb.is_some() {
            to.serialize_field("mem_max_mb", &self.mem_max_mb)?;
        }
        if !std::ops::Not::not(&self.redacted) {
            to.serialize_field("redacted", &self.redacted)?;
        }
        if self.account.is_some() {
            to.serialize_field("account", &self.account)?;
        }
        if !std::ops::Not::not(&self.auto) {
            to.serialize_field("auto", &self.auto)?;
        }
        if !std::ops::Not::not(&self.sandboxed) {
            to.serialize_field("sandboxed", &self.sandboxed)?;
        }
        if self.source.is_some() {
            to.serialize_field("source", &self.source)?;
        }
        if self.cloud.is_some() {
            to.serialize_field("cloud", &self.cloud)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TerminalInfo: write, read);

impl shed_record::Record for LabelSetParams {
    const NAME: &'static str = "LabelSetParams";
    const KEYS: &'static [&'static str] = &["name", "labels"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "labels", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            labels: shed_record::need(slots.0.1, "labels")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("labels", &self.labels)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(LabelSetParams: write, read);
