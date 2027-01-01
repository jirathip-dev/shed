impl shed_record::Record for Session {
    const NAME: &'static str = "Session";
    const KEYS: &'static [&'static str] = &["brief", "hide", "tools", "builtins", "ask", "settings"];
    const FIELDS: usize = 6;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Option<Brief>>,
            ::core::option::Option<Option<Hide>>,
            ::core::option::Option<Option<ToolList>>,
            ::core::option::Option<BTreeMap<Builtin, Switch>>,
            ::core::option::Option<Option<Ask>>,
            ::core::option::Option<Option<Addr>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "brief", map),
            1 => shed_record::fill(&mut slots.0.1, "hide", map),
            2 => shed_record::fill(&mut slots.0.2, "tools", map),
            3 => shed_record::fill(&mut slots.0.3, "builtins", map),
            4 => shed_record::fill(&mut slots.0.4, "ask", map),
            5 => shed_record::fill(&mut slots.0.5, "settings", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            brief: slots.0.0.unwrap_or(whole.brief),
            hide: slots.0.1.unwrap_or(whole.hide),
            tools: slots.0.2.unwrap_or(whole.tools),
            builtins: slots.0.3.unwrap_or(whole.builtins),
            ask: slots.0.4.unwrap_or(whole.ask),
            settings: slots.0.5.unwrap_or(whole.settings),
        })
    }

    fn count(&self) -> usize {
        usize::from(self.brief.is_some())
            + usize::from(self.hide.is_some())
            + usize::from(self.tools.is_some())
            + usize::from(!BTreeMap::is_empty(&self.builtins))
            + usize::from(self.ask.is_some())
            + usize::from(self.settings.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.brief.is_some() {
            to.serialize_field("brief", &self.brief)?;
        }
        if self.hide.is_some() {
            to.serialize_field("hide", &self.hide)?;
        }
        if self.tools.is_some() {
            to.serialize_field("tools", &self.tools)?;
        }
        if !BTreeMap::is_empty(&self.builtins) {
            to.serialize_field("builtins", &self.builtins)?;
        }
        if self.ask.is_some() {
            to.serialize_field("ask", &self.ask)?;
        }
        if self.settings.is_some() {
            to.serialize_field("settings", &self.settings)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Session: write, read);

impl shed_record::Record for Brief {
    const NAME: &'static str = "Brief";
    const KEYS: &'static [&'static str] = &["at", "set"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Addr>,
            ::core::option::Option<BTreeMap<Addr, Value>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "at", map),
            1 => shed_record::fill(&mut slots.0.1, "set", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            at: shed_record::need(slots.0.0, "at")?,
            set: slots.0.1.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(!BTreeMap::is_empty(&self.set))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("at", &self.at)?;
        if !BTreeMap::is_empty(&self.set) {
            to.serialize_field("set", &self.set)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Brief: write, read);

impl shed_record::Record for Hide {
    const NAME: &'static str = "Hide";
    const KEYS: &'static [&'static str] = &["set"];
    const FIELDS: usize = 1;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<BTreeMap<Addr, Value>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "set", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            set: slots.0.0.unwrap_or(whole.set),
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("set", &self.set)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Hide: write, read);

impl shed_record::Record for ToolList {
    const NAME: &'static str = "ToolList";
    const KEYS: &'static [&'static str] = &["at", "list", "always"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Addr>,
            ::core::option::Option<Listed>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "at", map),
            1 => shed_record::fill(&mut slots.0.1, "list", map),
            2 => shed_record::fill(&mut slots.0.2, "always", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            at: shed_record::need(slots.0.0, "at")?,
            list: shed_record::need(slots.0.1, "list")?,
            always: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(!Vec::is_empty(&self.always))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("at", &self.at)?;
        to.serialize_field("list", &self.list)?;
        if !Vec::is_empty(&self.always) {
            to.serialize_field("always", &self.always)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ToolList: write, read);

impl shed_record::Unit for Listed {
    const NAME: &'static str = "Listed";
    const WIRE: &'static [&'static str] = &["kept", "dropped"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Kept),
            1 => ::core::option::Option::Some(Self::Dropped),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Kept => (0, "kept"),
            Self::Dropped => (1, "dropped"),
        }
    }
}
shed_record::codec!(Listed: write_unit, read_unit);

impl shed_record::Unit for Builtin {
    const NAME: &'static str = "Builtin";
    const WIRE: &'static [&'static str] = &["web", "browser", "memory", "sub_agents", "skills"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Web),
            1 => ::core::option::Option::Some(Self::Browser),
            2 => ::core::option::Option::Some(Self::Memory),
            3 => ::core::option::Option::Some(Self::SubAgents),
            4 => ::core::option::Option::Some(Self::Skills),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Web => (0, "web"),
            Self::Browser => (1, "browser"),
            Self::Memory => (2, "memory"),
            Self::SubAgents => (3, "sub_agents"),
            Self::Skills => (4, "skills"),
        }
    }
}
shed_record::codec!(Builtin: write_unit, read_unit);

impl shed_record::Record for Ask {
    const NAME: &'static str = "Ask";
    const KEYS: &'static [&'static str] = &["set", "list", "silent", "silent_with"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<BTreeMap<Addr, Value>>,
            ::core::option::Option<Option<AskList>>,
            ::core::option::Option<Vec<Class>>,
            ::core::option::Option<BTreeMap<Builtin, Vec<Class>>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "set", map),
            1 => shed_record::fill(&mut slots.0.1, "list", map),
            2 => shed_record::fill(&mut slots.0.2, "silent", map),
            3 => shed_record::fill(&mut slots.0.3, "silent_with", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            set: slots.0.0.unwrap_or(whole.set),
            list: slots.0.1.unwrap_or(whole.list),
            silent: slots.0.2.unwrap_or(whole.silent),
            silent_with: slots.0.3.unwrap_or(whole.silent_with),
        })
    }

    fn count(&self) -> usize {
        usize::from(!BTreeMap::is_empty(&self.set))
            + usize::from(self.list.is_some())
            + usize::from(!Vec::is_empty(&self.silent))
            + usize::from(!BTreeMap::is_empty(&self.silent_with))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if !BTreeMap::is_empty(&self.set) {
            to.serialize_field("set", &self.set)?;
        }
        if self.list.is_some() {
            to.serialize_field("list", &self.list)?;
        }
        if !Vec::is_empty(&self.silent) {
            to.serialize_field("silent", &self.silent)?;
        }
        if !BTreeMap::is_empty(&self.silent_with) {
            to.serialize_field("silent_with", &self.silent_with)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Ask: write, read);

impl shed_record::Record for AskList {
    const NAME: &'static str = "AskList";
    const KEYS: &'static [&'static str] = &["at", "tools"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Addr>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "at", map),
            1 => shed_record::fill(&mut slots.0.1, "tools", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            at: shed_record::need(slots.0.0, "at")?,
            tools: shed_record::need(slots.0.1, "tools")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("at", &self.at)?;
        to.serialize_field("tools", &self.tools)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AskList: write, read);
