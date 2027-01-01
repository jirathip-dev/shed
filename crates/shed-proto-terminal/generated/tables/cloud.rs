impl shed_record::Unit for CloudWorkspace {
    const NAME: &'static str = "CloudWorkspace";
    const WIRE: &'static [&'static str] = &["git", "scratch"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Git),
            1 => ::core::option::Option::Some(Self::Scratch),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Git => (0, "git"),
            Self::Scratch => (1, "scratch"),
        }
    }
}
shed_record::codec!(CloudWorkspace: write_unit, read_unit);

impl shed_record::Unit for CloudPlace {
    const NAME: &'static str = "CloudPlace";
    const WIRE: &'static [&'static str] = &["host", "cloud"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Host),
            1 => ::core::option::Option::Some(Self::Cloud),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Host => (0, "host"),
            Self::Cloud => (1, "cloud"),
        }
    }
}
shed_record::codec!(CloudPlace: write_unit, read_unit);

impl shed_record::Unit for CloudBranch {
    const NAME: &'static str = "CloudBranch";
    const WIRE: &'static [&'static str] = &["at", "past", "lacks"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::At),
            1 => ::core::option::Option::Some(Self::Past),
            2 => ::core::option::Option::Some(Self::Lacks),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::At => (0, "at"),
            Self::Past => (1, "past"),
            Self::Lacks => (2, "lacks"),
        }
    }
}
shed_record::codec!(CloudBranch: write_unit, read_unit);

impl shed_record::Record for CloudEnded {
    const NAME: &'static str = "CloudEnded";
    const KEYS: &'static [&'static str] = &["machine", "deleted", "commit", "branch", "kept", "unsaved_lost"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<CloudBranch>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<bool>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "machine", map),
            1 => shed_record::fill(&mut slots.0.1, "deleted", map),
            2 => shed_record::fill(&mut slots.0.2, "commit", map),
            3 => shed_record::fill(&mut slots.0.3, "branch", map),
            4 => shed_record::fill(&mut slots.0.4, "kept", map),
            5 => shed_record::fill(&mut slots.0.5, "unsaved_lost", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            machine: shed_record::need(slots.0.0, "machine")?,
            deleted: shed_record::need(slots.0.1, "deleted")?,
            commit: shed_record::need(slots.0.2, "commit")?,
            branch: shed_record::need(slots.0.3, "branch")?,
            kept: shed_record::need(slots.0.4, "kept")?,
            unsaved_lost: shed_record::need(slots.0.5, "unsaved_lost")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.commit.is_some())
            + usize::from(self.branch.is_some())
            + usize::from(self.kept.is_some())
            + usize::from(self.unsaved_lost.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("machine", &self.machine)?;
        to.serialize_field("deleted", &self.deleted)?;
        if self.commit.is_some() {
            to.serialize_field("commit", &self.commit)?;
        }
        if self.branch.is_some() {
            to.serialize_field("branch", &self.branch)?;
        }
        if self.kept.is_some() {
            to.serialize_field("kept", &self.kept)?;
        }
        if self.unsaved_lost.is_some() {
            to.serialize_field("unsaved_lost", &self.unsaved_lost)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(CloudEnded: write, read);

impl shed_record::Record for CloudRun {
    const NAME: &'static str = "CloudRun";
    const KEYS: &'static [&'static str] = &["workspace", "fallback_local", "upstream"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<CloudWorkspace>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "workspace", map),
            1 => shed_record::fill(&mut slots.0.1, "fallback_local", map),
            2 => shed_record::fill(&mut slots.0.2, "upstream", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            workspace: slots.0.0.unwrap_or_default(),
            fallback_local: shed_record::need(slots.0.1, "fallback_local")?,
            upstream: shed_record::need(slots.0.2, "upstream")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.fallback_local.is_some())
            + usize::from(self.upstream.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("workspace", &self.workspace)?;
        if self.fallback_local.is_some() {
            to.serialize_field("fallback_local", &self.fallback_local)?;
        }
        if self.upstream.is_some() {
            to.serialize_field("upstream", &self.upstream)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(CloudRun: write, read);

impl shed_record::Record for CloudInfo {
    const NAME: &'static str = "CloudInfo";
    const KEYS: &'static [&'static str] = &["place", "name", "provider", "workspace", "key_id", "ended"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<CloudPlace>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<CloudWorkspace>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<CloudEnded>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "place", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "provider", map),
            3 => shed_record::fill(&mut slots.0.3, "workspace", map),
            4 => shed_record::fill(&mut slots.0.4, "key_id", map),
            5 => shed_record::fill(&mut slots.0.5, "ended", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            place: shed_record::need(slots.0.0, "place")?,
            name: shed_record::need(slots.0.1, "name")?,
            provider: shed_record::need(slots.0.2, "provider")?,
            workspace: shed_record::need(slots.0.3, "workspace")?,
            key_id: shed_record::need(slots.0.4, "key_id")?,
            ended: shed_record::need(slots.0.5, "ended")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.provider.is_some())
            + usize::from(self.workspace.is_some())
            + usize::from(self.key_id.is_some())
            + usize::from(self.ended.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("place", &self.place)?;
        to.serialize_field("name", &self.name)?;
        if self.provider.is_some() {
            to.serialize_field("provider", &self.provider)?;
        }
        if self.workspace.is_some() {
            to.serialize_field("workspace", &self.workspace)?;
        }
        if self.key_id.is_some() {
            to.serialize_field("key_id", &self.key_id)?;
        }
        if self.ended.is_some() {
            to.serialize_field("ended", &self.ended)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(CloudInfo: write, read);
