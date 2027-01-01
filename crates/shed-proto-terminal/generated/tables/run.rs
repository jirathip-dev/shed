impl shed_record::Record for RunParams {
    const NAME: &'static str = "RunParams";
    const KEYS: &'static [&'static str] = &["name", "id", "replace", "labels", "cwd", "keep", "idle_after", "cmd", "model", "effort", "env", "acp", "policy", "judge", "judge_secs", "questions", "resume", "fork", "portable_from", "mcp_servers", "tools", "no_default_mcp", "trust_project", "meta", "no_hibernate", "warm", "mem_max_mb", "machine", "parent", "rows", "cols", "account", "sandbox", "cloud"];
    const FIELDS: usize = 34;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<PathBuf>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
        ),
        (
            ::core::option::Option<Option<Policy>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<Value>>,
            ::core::option::Option<Option<shed_tools::Tools>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<serde_json::Map<String, Value>>>,
        ),
        (
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Parent>>,
            ::core::option::Option<Option<u16>>,
            ::core::option::Option<Option<u16>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<shed_proto_acp::Sandbox>>,
            ::core::option::Option<Option<crate::CloudRun>>,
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
            2 => shed_record::fill(&mut slots.0.2, "replace", map),
            3 => shed_record::fill(&mut slots.0.3, "labels", map),
            4 => shed_record::fill(&mut slots.0.4, "cwd", map),
            5 => shed_record::fill(&mut slots.0.5, "keep", map),
            6 => shed_record::fill(&mut slots.0.6, "idle_after", map),
            7 => shed_record::fill(&mut slots.0.7, "cmd", map),
            8 => shed_record::fill(&mut slots.0.8, "model", map),
            9 => shed_record::fill(&mut slots.0.9, "effort", map),
            10 => shed_record::fill(&mut slots.0.10, "env", map),
            11 => shed_record::fill(&mut slots.0.11, "acp", map),
            12 => shed_record::fill(&mut slots.1.0, "policy", map),
            13 => shed_record::fill(&mut slots.1.1, "judge", map),
            14 => shed_record::fill(&mut slots.1.2, "judge_secs", map),
            15 => shed_record::fill(&mut slots.1.3, "questions", map),
            16 => shed_record::fill(&mut slots.1.4, "resume", map),
            17 => shed_record::fill(&mut slots.1.5, "fork", map),
            18 => shed_record::fill(&mut slots.1.6, "portable_from", map),
            19 => shed_record::fill(&mut slots.1.7, "mcp_servers", map),
            20 => shed_record::fill(&mut slots.1.8, "tools", map),
            21 => shed_record::fill(&mut slots.1.9, "no_default_mcp", map),
            22 => shed_record::fill(&mut slots.1.10, "trust_project", map),
            23 => shed_record::fill(&mut slots.1.11, "meta", map),
            24 => shed_record::fill(&mut slots.2.0, "no_hibernate", map),
            25 => shed_record::fill(&mut slots.2.1, "warm", map),
            26 => shed_record::fill(&mut slots.2.2, "mem_max_mb", map),
            27 => shed_record::fill(&mut slots.2.3, "machine", map),
            28 => shed_record::fill(&mut slots.2.4, "parent", map),
            29 => shed_record::fill(&mut slots.2.5, "rows", map),
            30 => shed_record::fill(&mut slots.2.6, "cols", map),
            31 => shed_record::fill(&mut slots.2.7, "account", map),
            32 => shed_record::fill(&mut slots.2.8, "sandbox", map),
            33 => shed_record::fill(&mut slots.2.9, "cloud", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            id: shed_record::need(slots.0.1, "id")?,
            replace: slots.0.2.unwrap_or_default(),
            labels: slots.0.3.unwrap_or_default(),
            cwd: shed_record::need(slots.0.4, "cwd")?,
            keep: slots.0.5.unwrap_or_default(),
            idle_after: shed_record::need(slots.0.6, "idle_after")?,
            cmd: shed_record::need(slots.0.7, "cmd")?,
            model: shed_record::need(slots.0.8, "model")?,
            effort: shed_record::need(slots.0.9, "effort")?,
            env: slots.0.10.unwrap_or_default(),
            acp: shed_record::need(slots.0.11, "acp")?,
            policy: shed_record::need(slots.1.0, "policy")?,
            judge: slots.1.1.unwrap_or_default(),
            judge_secs: shed_record::need(slots.1.2, "judge_secs")?,
            questions: slots.1.3.unwrap_or_default(),
            resume: shed_record::need(slots.1.4, "resume")?,
            fork: shed_record::need(slots.1.5, "fork")?,
            portable_from: shed_record::need(slots.1.6, "portable_from")?,
            mcp_servers: slots.1.7.unwrap_or_default(),
            tools: shed_record::need(slots.1.8, "tools")?,
            no_default_mcp: slots.1.9.unwrap_or_default(),
            trust_project: slots.1.10.unwrap_or_default(),
            meta: shed_record::need(slots.1.11, "meta")?,
            no_hibernate: slots.2.0.unwrap_or_default(),
            warm: slots.2.1.unwrap_or_default(),
            mem_max_mb: shed_record::need(slots.2.2, "mem_max_mb")?,
            machine: shed_record::need(slots.2.3, "machine")?,
            parent: shed_record::need(slots.2.4, "parent")?,
            rows: shed_record::need(slots.2.5, "rows")?,
            cols: shed_record::need(slots.2.6, "cols")?,
            account: shed_record::need(slots.2.7, "account")?,
            sandbox: shed_record::need(slots.2.8, "sandbox")?,
            cloud: shed_record::need(slots.2.9, "cloud")?,
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.name.is_some())
            + usize::from(self.id.is_some())
            + usize::from(!std::ops::Not::not(&self.replace))
            + usize::from(self.idle_after.is_some())
            + usize::from(self.model.is_some())
            + usize::from(self.effort.is_some())
            + usize::from(!BTreeMap::is_empty(&self.env))
            + usize::from(self.acp.is_some())
            + usize::from(self.policy.is_some())
            + usize::from(!Vec::is_empty(&self.judge))
            + usize::from(self.judge_secs.is_some())
            + usize::from(!std::ops::Not::not(&self.questions))
            + usize::from(self.resume.is_some())
            + usize::from(self.fork.is_some())
            + usize::from(self.portable_from.is_some())
            + usize::from(!Vec::is_empty(&self.mcp_servers))
            + usize::from(self.tools.is_some())
            + usize::from(!std::ops::Not::not(&self.no_default_mcp))
            + usize::from(!std::ops::Not::not(&self.trust_project))
            + usize::from(self.meta.is_some())
            + usize::from(!std::ops::Not::not(&self.no_hibernate))
            + usize::from(!std::ops::Not::not(&self.warm))
            + usize::from(self.mem_max_mb.is_some())
            + usize::from(self.machine.is_some())
            + usize::from(self.parent.is_some())
            + usize::from(self.rows.is_some())
            + usize::from(self.cols.is_some())
            + usize::from(self.account.is_some())
            + usize::from(self.sandbox.is_some())
            + usize::from(self.cloud.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.name.is_some() {
            to.serialize_field("name", &self.name)?;
        }
        if self.id.is_some() {
            to.serialize_field("id", &self.id)?;
        }
        if !std::ops::Not::not(&self.replace) {
            to.serialize_field("replace", &self.replace)?;
        }
        to.serialize_field("labels", &self.labels)?;
        to.serialize_field("cwd", &self.cwd)?;
        to.serialize_field("keep", &self.keep)?;
        if self.idle_after.is_some() {
            to.serialize_field("idle_after", &self.idle_after)?;
        }
        to.serialize_field("cmd", &self.cmd)?;
        if self.model.is_some() {
            to.serialize_field("model", &self.model)?;
        }
        if self.effort.is_some() {
            to.serialize_field("effort", &self.effort)?;
        }
        if !BTreeMap::is_empty(&self.env) {
            to.serialize_field("env", &self.env)?;
        }
        if self.acp.is_some() {
            to.serialize_field("acp", &self.acp)?;
        }
        if self.policy.is_some() {
            to.serialize_field("policy", &self.policy)?;
        }
        if !Vec::is_empty(&self.judge) {
            to.serialize_field("judge", &self.judge)?;
        }
        if self.judge_secs.is_some() {
            to.serialize_field("judge_secs", &self.judge_secs)?;
        }
        if !std::ops::Not::not(&self.questions) {
            to.serialize_field("questions", &self.questions)?;
        }
        if self.resume.is_some() {
            to.serialize_field("resume", &self.resume)?;
        }
        if self.fork.is_some() {
            to.serialize_field("fork", &self.fork)?;
        }
        if self.portable_from.is_some() {
            to.serialize_field("portable_from", &self.portable_from)?;
        }
        if !Vec::is_empty(&self.mcp_servers) {
            to.serialize_field("mcp_servers", &self.mcp_servers)?;
        }
        if self.tools.is_some() {
            to.serialize_field("tools", &self.tools)?;
        }
        if !std::ops::Not::not(&self.no_default_mcp) {
            to.serialize_field("no_default_mcp", &self.no_default_mcp)?;
        }
        if !std::ops::Not::not(&self.trust_project) {
            to.serialize_field("trust_project", &self.trust_project)?;
        }
        if self.meta.is_some() {
            to.serialize_field("meta", &self.meta)?;
        }
        if !std::ops::Not::not(&self.no_hibernate) {
            to.serialize_field("no_hibernate", &self.no_hibernate)?;
        }
        if !std::ops::Not::not(&self.warm) {
            to.serialize_field("warm", &self.warm)?;
        }
        if self.mem_max_mb.is_some() {
            to.serialize_field("mem_max_mb", &self.mem_max_mb)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        if self.parent.is_some() {
            to.serialize_field("parent", &self.parent)?;
        }
        if self.rows.is_some() {
            to.serialize_field("rows", &self.rows)?;
        }
        if self.cols.is_some() {
            to.serialize_field("cols", &self.cols)?;
        }
        if self.account.is_some() {
            to.serialize_field("account", &self.account)?;
        }
        if self.sandbox.is_some() {
            to.serialize_field("sandbox", &self.sandbox)?;
        }
        if self.cloud.is_some() {
            to.serialize_field("cloud", &self.cloud)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(RunParams: write, read);

impl shed_record::Record for Parent {
    const NAME: &'static str = "Parent";
    const KEYS: &'static [&'static str] = &["name", "outlive", "notify"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "outlive", map),
            2 => shed_record::fill(&mut slots.0.2, "notify", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            outlive: slots.0.1.unwrap_or_default(),
            notify: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(!std::ops::Not::not(&self.outlive))
            + usize::from(!std::ops::Not::not(&self.notify))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if !std::ops::Not::not(&self.outlive) {
            to.serialize_field("outlive", &self.outlive)?;
        }
        if !std::ops::Not::not(&self.notify) {
            to.serialize_field("notify", &self.notify)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Parent: write, read);
