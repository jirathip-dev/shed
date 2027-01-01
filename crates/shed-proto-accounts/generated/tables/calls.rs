impl shed_record::Record for UsageDay {
    const NAME: &'static str = "UsageDay";
    const KEYS: &'static [&'static str] = &["day", "provider", "account", "agent", "tokens", "cost"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Tokens>,
            ::core::option::Option<Cost>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "day", map),
            1 => shed_record::fill(&mut slots.0.1, "provider", map),
            2 => shed_record::fill(&mut slots.0.2, "account", map),
            3 => shed_record::fill(&mut slots.0.3, "agent", map),
            4 => shed_record::fill(&mut slots.0.4, "tokens", map),
            5 => shed_record::fill(&mut slots.0.5, "cost", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            day: shed_record::need(slots.0.0, "day")?,
            provider: shed_record::need(slots.0.1, "provider")?,
            account: shed_record::need(slots.0.2, "account")?,
            agent: shed_record::need(slots.0.3, "agent")?,
            tokens: shed_record::need(slots.0.4, "tokens")?,
            cost: shed_record::need(slots.0.5, "cost")?,
        })
    }

    fn count(&self) -> usize {
        6
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("day", &self.day)?;
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("account", &self.account)?;
        to.serialize_field("agent", &self.agent)?;
        to.serialize_field("tokens", &self.tokens)?;
        to.serialize_field("cost", &self.cost)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(UsageDay: write, read);

impl shed_record::Record for UsageParams {
    const NAME: &'static str = "UsageParams";
    const KEYS: &'static [&'static str] = &["from", "to", "account", "agent"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "from", map),
            1 => shed_record::fill(&mut slots.0.1, "to", map),
            2 => shed_record::fill(&mut slots.0.2, "account", map),
            3 => shed_record::fill(&mut slots.0.3, "agent", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            from: shed_record::need(slots.0.0, "from")?,
            to: shed_record::need(slots.0.1, "to")?,
            account: shed_record::need(slots.0.2, "account")?,
            agent: shed_record::need(slots.0.3, "agent")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.account.is_some())
            + usize::from(self.agent.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("from", &self.from)?;
        to.serialize_field("to", &self.to)?;
        if self.account.is_some() {
            to.serialize_field("account", &self.account)?;
        }
        if self.agent.is_some() {
            to.serialize_field("agent", &self.agent)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(UsageParams: write, read);

impl shed_record::Record for AccountAdd {
    const NAME: &'static str = "AccountAdd";
    const KEYS: &'static [&'static str] = &["provider", "name", "folder", "token_file", "machine"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<PathBuf>>,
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
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "folder", map),
            3 => shed_record::fill(&mut slots.0.3, "token_file", map),
            4 => shed_record::fill(&mut slots.0.4, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            folder: shed_record::need(slots.0.2, "folder")?,
            token_file: shed_record::need(slots.0.3, "token_file")?,
            machine: shed_record::need(slots.0.4, "machine")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.folder.is_some())
            + usize::from(self.token_file.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        if self.folder.is_some() {
            to.serialize_field("folder", &self.folder)?;
        }
        if self.token_file.is_some() {
            to.serialize_field("token_file", &self.token_file)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountAdd: write, read);

impl shed_record::Record for AccountName {
    const NAME: &'static str = "AccountName";
    const KEYS: &'static [&'static str] = &["provider", "name", "file_at", "machine"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<String>>,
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
            2 => shed_record::fill(&mut slots.0.2, "file_at", map),
            3 => shed_record::fill(&mut slots.0.3, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            file_at: shed_record::need(slots.0.2, "file_at")?,
            machine: shed_record::need(slots.0.3, "machine")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.file_at.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        if self.file_at.is_some() {
            to.serialize_field("file_at", &self.file_at)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountName: write, read);

impl shed_record::Record for AccountSet {
    const NAME: &'static str = "AccountSet";
    const KEYS: &'static [&'static str] = &["provider", "name", "ends", "machine"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "ends", map),
            3 => shed_record::fill(&mut slots.0.3, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            ends: shed_record::need(slots.0.2, "ends")?,
            machine: shed_record::need(slots.0.3, "machine")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.ends.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        if self.ends.is_some() {
            to.serialize_field("ends", &self.ends)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountSet: write, read);

impl shed_record::Record for AccountUse {
    const NAME: &'static str = "AccountUse";
    const KEYS: &'static [&'static str] = &["provider", "name", "machine"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            machine: shed_record::need(slots.0.2, "machine")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.name.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        if self.name.is_some() {
            to.serialize_field("name", &self.name)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountUse: write, read);

impl shed_record::Record for AccountMoves {
    const NAME: &'static str = "AccountMoves";
    const KEYS: &'static [&'static str] = &["moved", "stayed"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<Stayed>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "moved", map),
            1 => shed_record::fill(&mut slots.0.1, "stayed", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            moved: shed_record::need(slots.0.0, "moved")?,
            stayed: shed_record::need(slots.0.1, "stayed")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("moved", &self.moved)?;
        to.serialize_field("stayed", &self.stayed)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountMoves: write, read);

impl shed_record::Record for Stayed {
    const NAME: &'static str = "Stayed";
    const KEYS: &'static [&'static str] = &["terminal", "why"];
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
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "why", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            why: shed_record::need(slots.0.1, "why")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("terminal", &self.terminal)?;
        to.serialize_field("why", &self.why)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Stayed: write, read);

impl shed_record::Record for AccountsParams {
    const NAME: &'static str = "AccountsParams";
    const KEYS: &'static [&'static str] = &["provider", "machine"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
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
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            machine: shed_record::need(slots.0.1, "machine")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.provider.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.provider.is_some() {
            to.serialize_field("provider", &self.provider)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountsParams: write, read);

impl shed_record::Record for Login {
    const NAME: &'static str = "Login";
    const KEYS: &'static [&'static str] = &["terminal", "link", "code", "answer", "file_at"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<LoginAnswer>>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "link", map),
            2 => shed_record::fill(&mut slots.0.2, "code", map),
            3 => shed_record::fill(&mut slots.0.3, "answer", map),
            4 => shed_record::fill(&mut slots.0.4, "file_at", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            link: shed_record::need(slots.0.1, "link")?,
            code: shed_record::need(slots.0.2, "code")?,
            answer: shed_record::need(slots.0.3, "answer")?,
            file_at: shed_record::need(slots.0.4, "file_at")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.link.is_some())
            + usize::from(self.code.is_some())
            + usize::from(self.answer.is_some())
            + usize::from(self.file_at.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("terminal", &self.terminal)?;
        if self.link.is_some() {
            to.serialize_field("link", &self.link)?;
        }
        if self.code.is_some() {
            to.serialize_field("code", &self.code)?;
        }
        if self.answer.is_some() {
            to.serialize_field("answer", &self.answer)?;
        }
        if self.file_at.is_some() {
            to.serialize_field("file_at", &self.file_at)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Login: write, read);

impl shed_record::Record for AccountLogin {
    const NAME: &'static str = "AccountLogin";
    const KEYS: &'static [&'static str] = &["provider", "name", "token", "remote", "machine"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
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
            0 => shed_record::fill(&mut slots.0.0, "provider", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "token", map),
            3 => shed_record::fill(&mut slots.0.3, "remote", map),
            4 => shed_record::fill(&mut slots.0.4, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            token: slots.0.2.unwrap_or_default(),
            remote: slots.0.3.unwrap_or_default(),
            machine: shed_record::need(slots.0.4, "machine")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(!std::ops::Not::not(&self.token))
            + usize::from(!std::ops::Not::not(&self.remote))
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        if !std::ops::Not::not(&self.token) {
            to.serialize_field("token", &self.token)?;
        }
        if !std::ops::Not::not(&self.remote) {
            to.serialize_field("remote", &self.remote)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountLogin: write, read);

impl shed_record::Record for AccountAnswer {
    const NAME: &'static str = "AccountAnswer";
    const KEYS: &'static [&'static str] = &["provider", "name", "answer", "machine"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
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
            2 => shed_record::fill(&mut slots.0.2, "answer", map),
            3 => shed_record::fill(&mut slots.0.3, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            provider: shed_record::need(slots.0.0, "provider")?,
            name: shed_record::need(slots.0.1, "name")?,
            answer: shed_record::need(slots.0.2, "answer")?,
            machine: shed_record::need(slots.0.3, "machine")?,
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("name", &self.name)?;
        to.serialize_field("answer", &self.answer)?;
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AccountAnswer: write, read);
