impl shed_record::Record for ExecParams {
    const NAME: &'static str = "ExecParams";
    const KEYS: &'static [&'static str] = &["cmd", "cwd", "timeout", "stdin", "env", "machine", "sandbox", "slot"];
    const FIELDS: usize = 8;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<PathBuf>>,
            ::core::option::Option<Option<f64>>,
            ::core::option::Option<Vec<u8>>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<shed_proto_acp::Sandbox>>,
            ::core::option::Option<Option<crate::Slot>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "cmd", map),
            1 => shed_record::fill(&mut slots.0.1, "cwd", map),
            2 => shed_record::fill(&mut slots.0.2, "timeout", map),
            3 => shed_record::fill(&mut slots.0.3, "stdin", map),
            4 => shed_record::fill(&mut slots.0.4, "env", map),
            5 => shed_record::fill(&mut slots.0.5, "machine", map),
            6 => shed_record::fill(&mut slots.0.6, "sandbox", map),
            7 => shed_record::fill(&mut slots.0.7, "slot", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            cmd: shed_record::need(slots.0.0, "cmd")?,
            cwd: shed_record::need(slots.0.1, "cwd")?,
            timeout: shed_record::need(slots.0.2, "timeout")?,
            stdin: slots.0.3.unwrap_or_default(),
            env: slots.0.4.unwrap_or_default(),
            machine: shed_record::need(slots.0.5, "machine")?,
            sandbox: shed_record::need(slots.0.6, "sandbox")?,
            slot: shed_record::need(slots.0.7, "slot")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.cwd.is_some())
            + usize::from(self.timeout.is_some())
            + usize::from(!Vec::is_empty(&self.stdin))
            + usize::from(!BTreeMap::is_empty(&self.env))
            + usize::from(self.machine.is_some())
            + usize::from(self.sandbox.is_some())
            + usize::from(self.slot.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("cmd", &self.cmd)?;
        if self.cwd.is_some() {
            to.serialize_field("cwd", &self.cwd)?;
        }
        if self.timeout.is_some() {
            to.serialize_field("timeout", &self.timeout)?;
        }
        if !Vec::is_empty(&self.stdin) {
            to.serialize_field("stdin", &self.stdin)?;
        }
        if !BTreeMap::is_empty(&self.env) {
            to.serialize_field("env", &self.env)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        if self.sandbox.is_some() {
            to.serialize_field("sandbox", &self.sandbox)?;
        }
        if self.slot.is_some() {
            to.serialize_field("slot", &self.slot)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ExecParams: write, read);

impl shed_record::Record for ExecResult {
    const NAME: &'static str = "ExecResult";
    const KEYS: &'static [&'static str] = &["code", "stdout", "stderr"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<i32>,
            ::core::option::Option<Vec<u8>>,
            ::core::option::Option<Vec<u8>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "code", map),
            1 => shed_record::fill(&mut slots.0.1, "stdout", map),
            2 => shed_record::fill(&mut slots.0.2, "stderr", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            code: shed_record::need(slots.0.0, "code")?,
            stdout: shed_record::need(slots.0.1, "stdout")?,
            stderr: shed_record::need(slots.0.2, "stderr")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("code", &self.code)?;
        to.serialize_field("stdout", &self.stdout)?;
        to.serialize_field("stderr", &self.stderr)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ExecResult: write, read);

impl shed_record::Record for FileParams {
    const NAME: &'static str = "FileParams";
    const KEYS: &'static [&'static str] = &["path", "data", "lines", "mode", "machine"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
            ::core::option::Option<Option<Vec<u8>>>,
            ::core::option::Option<Option<Span>>,
            ::core::option::Option<Option<u32>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "data", map),
            2 => shed_record::fill(&mut slots.0.2, "lines", map),
            3 => shed_record::fill(&mut slots.0.3, "mode", map),
            4 => shed_record::fill(&mut slots.0.4, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            data: shed_record::need(slots.0.1, "data")?,
            lines: shed_record::need(slots.0.2, "lines")?,
            mode: shed_record::need(slots.0.3, "mode")?,
            machine: shed_record::need(slots.0.4, "machine")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.data.is_some())
            + usize::from(self.lines.is_some())
            + usize::from(self.mode.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        if self.data.is_some() {
            to.serialize_field("data", &self.data)?;
        }
        if self.lines.is_some() {
            to.serialize_field("lines", &self.lines)?;
        }
        if self.mode.is_some() {
            to.serialize_field("mode", &self.mode)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(FileParams: write, read);
