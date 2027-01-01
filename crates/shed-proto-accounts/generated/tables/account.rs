impl shed_record::Record for Usage {
    const NAME: &'static str = "Usage";
    const KEYS: &'static [&'static str] = &["windows", "read_at", "extra"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<Window>>,
            ::core::option::Option<u64>,
            ::core::option::Option<Option<bool>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "windows", map),
            1 => shed_record::fill(&mut slots.0.1, "read_at", map),
            2 => shed_record::fill(&mut slots.0.2, "extra", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            windows: shed_record::need(slots.0.0, "windows")?,
            read_at: shed_record::need(slots.0.1, "read_at")?,
            extra: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.extra.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("windows", &self.windows)?;
        to.serialize_field("read_at", &self.read_at)?;
        if self.extra.is_some() {
            to.serialize_field("extra", &self.extra)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Usage: write, read);

impl shed_record::Record for Window {
    const NAME: &'static str = "Window";
    const KEYS: &'static [&'static str] = &["id", "used_pct", "resets_at"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<u32>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "used_pct", map),
            2 => shed_record::fill(&mut slots.0.2, "resets_at", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            used_pct: shed_record::need(slots.0.1, "used_pct")?,
            resets_at: shed_record::need(slots.0.2, "resets_at")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("used_pct", &self.used_pct)?;
        to.serialize_field("resets_at", &self.resets_at)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Window: write, read);

impl shed_record::Record for Balance {
    const NAME: &'static str = "Balance";
    const KEYS: &'static [&'static str] = &["currency", "total", "read_at"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<f64>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "currency", map),
            1 => shed_record::fill(&mut slots.0.1, "total", map),
            2 => shed_record::fill(&mut slots.0.2, "read_at", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            currency: shed_record::need(slots.0.0, "currency")?,
            total: shed_record::need(slots.0.1, "total")?,
            read_at: shed_record::need(slots.0.2, "read_at")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("currency", &self.currency)?;
        to.serialize_field("total", &self.total)?;
        to.serialize_field("read_at", &self.read_at)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Balance: write, read);

impl shed_record::Record for Account {
    const NAME: &'static str = "Account";
    const KEYS: &'static [&'static str] = &["provider", "name", "folder", "adopted", "flow", "who", "line", "drift", "checked_at", "retry_at", "limited_until", "usage", "balance", "spend", "token", "setup", "runs", "login", "preferred", "ends"];
    const FIELDS: usize = 20;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<PathBuf>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<shed_proto_flow::flow::Flow<shed_proto_flow::flow::account::State>>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<Drift>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<Usage>>,
        ),
        (
            ::core::option::Option<Option<Balance>>,
            ::core::option::Option<Option<Spend>>,
            ::core::option::Option<Option<TokenInfo>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<u32>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<AccountEnd>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "folder", map),
            3 => shed_record::fill(&mut slots.0.3, "adopted", map),
            4 => shed_record::fill(&mut slots.0.4, "flow", map),
            5 => shed_record::fill(&mut slots.0.5, "who", map),
            6 => shed_record::fill(&mut slots.0.6, "line", map),
            7 => shed_record::fill(&mut slots.0.7, "drift", map),
            8 => shed_record::fill(&mut slots.0.8, "checked_at", map),
            9 => shed_record::fill(&mut slots.0.9, "retry_at", map),
            10 => shed_record::fill(&mut slots.0.10, "limited_until", map),
            11 => shed_record::fill(&mut slots.0.11, "usage", map),
            12 => shed_record::fill(&mut slots.1.0, "balance", map),
            13 => shed_record::fill(&mut slots.1.1, "spend", map),
            14 => shed_record::fill(&mut slots.1.2, "token", map),
            15 => shed_record::fill(&mut slots.1.3, "setup", map),
            16 => shed_record::fill(&mut slots.1.4, "runs", map),
            17 => shed_record::fill(&mut slots.1.5, "login", map),
            18 => shed_record::fill(&mut slots.1.6, "preferred", map),
            19 => shed_record::fill(&mut slots.1.7, "ends", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            folder: slots.0.2.unwrap_or_default(),
            adopted: slots.0.3.unwrap_or_default(),
            flow: slots.0.4.unwrap_or_default(),
            who: slots.0.5.unwrap_or_default(),
            line: slots.0.6.unwrap_or_default(),
            drift: slots.0.7.unwrap_or_default(),
            checked_at: slots.0.8.unwrap_or_default(),
            retry_at: slots.0.9.unwrap_or_default(),
            limited_until: slots.0.10.unwrap_or_default(),
            usage: slots.0.11.unwrap_or_default(),
            balance: slots.1.0.unwrap_or_default(),
            spend: slots.1.1.unwrap_or_default(),
            token: slots.1.2.unwrap_or_default(),
            setup: slots.1.3.unwrap_or_default(),
            runs: slots.1.4.unwrap_or_default(),
            login: slots.1.5.unwrap_or_default(),
            preferred: slots.1.6.unwrap_or_default(),
            ends: slots.1.7.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        6
            + usize::from(self.folder.is_some())
            + usize::from(self.flow.is_some())
            + usize::from(self.who.is_some())
            + usize::from(self.drift.is_some())
            + usize::from(self.checked_at.is_some())
            + usize::from(self.retry_at.is_some())
            + usize::from(self.limited_until.is_some())
            + usize::from(self.usage.is_some())
            + usize::from(self.balance.is_some())
            + usize::from(self.spend.is_some())
            + usize::from(self.token.is_some())
            + usize::from(self.login.is_some())
            + usize::from(!std::ops::Not::not(&self.preferred))
            + usize::from(self.ends.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        if self.folder.is_some() {
            to.serialize_field("folder", &self.folder)?;
        }
        to.serialize_field("adopted", &self.adopted)?;
        if self.flow.is_some() {
            to.serialize_field("flow", &self.flow)?;
        }
        if self.who.is_some() {
            to.serialize_field("who", &self.who)?;
        }
        to.serialize_field("line", &self.line)?;
        if self.drift.is_some() {
            to.serialize_field("drift", &self.drift)?;
        }
        if self.checked_at.is_some() {
            to.serialize_field("checked_at", &self.checked_at)?;
        }
        if self.retry_at.is_some() {
            to.serialize_field("retry_at", &self.retry_at)?;
        }
        if self.limited_until.is_some() {
            to.serialize_field("limited_until", &self.limited_until)?;
        }
        if self.usage.is_some() {
            to.serialize_field("usage", &self.usage)?;
        }
        if self.balance.is_some() {
            to.serialize_field("balance", &self.balance)?;
        }
        if self.spend.is_some() {
            to.serialize_field("spend", &self.spend)?;
        }
        if self.token.is_some() {
            to.serialize_field("token", &self.token)?;
        }
        to.serialize_field("setup", &self.setup)?;
        to.serialize_field("runs", &self.runs)?;
        if self.login.is_some() {
            to.serialize_field("login", &self.login)?;
        }
        if !std::ops::Not::not(&self.preferred) {
            to.serialize_field("preferred", &self.preferred)?;
        }
        if self.ends.is_some() {
            to.serialize_field("ends", &self.ends)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Account: write, read);

impl shed_record::Record for AccountEnd {
    const NAME: &'static str = "AccountEnd";
    const KEYS: &'static [&'static str] = &["on", "phase"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<EndPhase>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "on", map),
            1 => shed_record::fill(&mut slots.0.1, "phase", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            on: shed_record::need(slots.0.0, "on")?,
            phase: shed_record::need(slots.0.1, "phase")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("on", &self.on)?;
        to.serialize_field("phase", &self.phase)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountEnd: write, read);

impl shed_record::Unit for EndPhase {
    const NAME: &'static str = "EndPhase";
    const WIRE: &'static [&'static str] = &["ends", "ending", "ended"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Ends),
            1 => ::core::option::Option::Some(Self::Ending),
            2 => ::core::option::Option::Some(Self::Ended),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Ends => (0, "ends"),
            Self::Ending => (1, "ending"),
            Self::Ended => (2, "ended"),
        }
    }
}
shed_record::codec!(EndPhase: write_unit, read_unit);

impl shed_record::Unit for Drift {
    const NAME: &'static str = "Drift";
    const WIRE: &'static [&'static str] = &["clear", "drifted", "unknown"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Clear),
            1 => ::core::option::Option::Some(Self::Drifted),
            2 => ::core::option::Option::Some(Self::Unknown),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Clear => (0, "clear"),
            Self::Drifted => (1, "drifted"),
            Self::Unknown => (2, "unknown"),
        }
    }
}
shed_record::codec!(Drift: write_unit, read_unit);

impl shed_record::Record for TokenInfo {
    const NAME: &'static str = "TokenInfo";
    const KEYS: &'static [&'static str] = &["saved_at", "expires_at", "rejected"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "saved_at", map),
            1 => shed_record::fill(&mut slots.0.1, "expires_at", map),
            2 => shed_record::fill(&mut slots.0.2, "rejected", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            saved_at: shed_record::need(slots.0.0, "saved_at")?,
            expires_at: slots.0.1.unwrap_or_default(),
            rejected: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.expires_at.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("saved_at", &self.saved_at)?;
        if self.expires_at.is_some() {
            to.serialize_field("expires_at", &self.expires_at)?;
        }
        to.serialize_field("rejected", &self.rejected)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TokenInfo: write, read);
