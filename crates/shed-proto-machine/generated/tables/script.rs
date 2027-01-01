impl shed_record::Record for ScriptParams {
    const NAME: &'static str = "ScriptParams";
    const KEYS: &'static [&'static str] = &["code", "timeout", "machine", "caller", "check"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<f64>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Caller>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "code", map),
            1 => shed_record::fill(&mut slots.0.1, "timeout", map),
            2 => shed_record::fill(&mut slots.0.2, "machine", map),
            3 => shed_record::fill(&mut slots.0.3, "caller", map),
            4 => shed_record::fill(&mut slots.0.4, "check", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            code: shed_record::need(slots.0.0, "code")?,
            timeout: shed_record::need(slots.0.1, "timeout")?,
            machine: shed_record::need(slots.0.2, "machine")?,
            caller: shed_record::need(slots.0.3, "caller")?,
            check: slots.0.4.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.timeout.is_some())
            + usize::from(self.machine.is_some())
            + usize::from(self.caller.is_some())
            + usize::from(!std::ops::Not::not(&self.check))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("code", &self.code)?;
        if self.timeout.is_some() {
            to.serialize_field("timeout", &self.timeout)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        if self.caller.is_some() {
            to.serialize_field("caller", &self.caller)?;
        }
        if !std::ops::Not::not(&self.check) {
            to.serialize_field("check", &self.check)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ScriptParams: write, read);

impl shed_record::Record for Caller {
    const NAME: &'static str = "Caller";
    const KEYS: &'static [&'static str] = &["terminal", "cwd", "role"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<PathBuf>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "cwd", map),
            2 => shed_record::fill(&mut slots.0.2, "role", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            cwd: shed_record::need(slots.0.1, "cwd")?,
            role: shed_record::need(slots.0.2, "role")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.terminal.is_some())
            + usize::from(self.cwd.is_some())
            + usize::from(self.role.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.terminal.is_some() {
            to.serialize_field("terminal", &self.terminal)?;
        }
        if self.cwd.is_some() {
            to.serialize_field("cwd", &self.cwd)?;
        }
        if self.role.is_some() {
            to.serialize_field("role", &self.role)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Caller: write, read);

impl shed_record::Record for ScriptResult {
    const NAME: &'static str = "ScriptResult";
    const KEYS: &'static [&'static str] = &["result", "error", "logs", "calls", "acting", "ms"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<ScriptError>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<u64>,
            ::core::option::Option<Vec<Acting>>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "result", map),
            1 => shed_record::fill(&mut slots.0.1, "error", map),
            2 => shed_record::fill(&mut slots.0.2, "logs", map),
            3 => shed_record::fill(&mut slots.0.3, "calls", map),
            4 => shed_record::fill(&mut slots.0.4, "acting", map),
            5 => shed_record::fill(&mut slots.0.5, "ms", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            result: shed_record::need(slots.0.0, "result")?,
            error: shed_record::need(slots.0.1, "error")?,
            logs: shed_record::need(slots.0.2, "logs")?,
            calls: shed_record::need(slots.0.3, "calls")?,
            acting: shed_record::need(slots.0.4, "acting")?,
            ms: shed_record::need(slots.0.5, "ms")?,
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.result.is_some())
            + usize::from(self.error.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.result.is_some() {
            to.serialize_field("result", &self.result)?;
        }
        if self.error.is_some() {
            to.serialize_field("error", &self.error)?;
        }
        to.serialize_field("logs", &self.logs)?;
        to.serialize_field("calls", &self.calls)?;
        to.serialize_field("acting", &self.acting)?;
        to.serialize_field("ms", &self.ms)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ScriptResult: write, read);

impl shed_record::Record for Acting {
    const NAME: &'static str = "Acting";
    const KEYS: &'static [&'static str] = &["method", "params", "result", "error"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<ActingError>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "method", map),
            1 => shed_record::fill(&mut slots.0.1, "params", map),
            2 => shed_record::fill(&mut slots.0.2, "result", map),
            3 => shed_record::fill(&mut slots.0.3, "error", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            method: shed_record::need(slots.0.0, "method")?,
            params: shed_record::need(slots.0.1, "params")?,
            result: shed_record::need(slots.0.2, "result")?,
            error: shed_record::need(slots.0.3, "error")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.params.is_some())
            + usize::from(self.result.is_some())
            + usize::from(self.error.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("method", &self.method)?;
        if self.params.is_some() {
            to.serialize_field("params", &self.params)?;
        }
        if self.result.is_some() {
            to.serialize_field("result", &self.result)?;
        }
        if self.error.is_some() {
            to.serialize_field("error", &self.error)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Acting: write, read);

impl shed_record::Record for ActingError {
    const NAME: &'static str = "ActingError";
    const KEYS: &'static [&'static str] = &["code", "message"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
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
            0 => shed_record::fill(&mut slots.0.0, "code", map),
            1 => shed_record::fill(&mut slots.0.1, "message", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            code: shed_record::need(slots.0.0, "code")?,
            message: shed_record::need(slots.0.1, "message")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("code", &self.code)?;
        to.serialize_field("message", &self.message)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ActingError: write, read);

impl shed_record::Record for ScriptError {
    const NAME: &'static str = "ScriptError";
    const KEYS: &'static [&'static str] = &["name", "message", "line", "column", "code", "method"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<u32>,
            ::core::option::Option<u32>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "message", map),
            2 => shed_record::fill(&mut slots.0.2, "line", map),
            3 => shed_record::fill(&mut slots.0.3, "column", map),
            4 => shed_record::fill(&mut slots.0.4, "code", map),
            5 => shed_record::fill(&mut slots.0.5, "method", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            message: shed_record::need(slots.0.1, "message")?,
            line: shed_record::need(slots.0.2, "line")?,
            column: shed_record::need(slots.0.3, "column")?,
            code: shed_record::need(slots.0.4, "code")?,
            method: shed_record::need(slots.0.5, "method")?,
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.code.is_some())
            + usize::from(self.method.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("message", &self.message)?;
        to.serialize_field("line", &self.line)?;
        to.serialize_field("column", &self.column)?;
        if self.code.is_some() {
            to.serialize_field("code", &self.code)?;
        }
        if self.method.is_some() {
            to.serialize_field("method", &self.method)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ScriptError: write, read);
