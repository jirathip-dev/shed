impl shed_record::Record for Tool {
    const NAME: &'static str = "Tool";
    const KEYS: &'static [&'static str] = &["name", "exe"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<PathBuf>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "exe", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            exe: shed_record::need(slots.0.1, "exe")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("exe", &self.exe)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Tool: write, read);

impl shed_record::Record for Source {
    const NAME: &'static str = "Source";
    const KEYS: &'static [&'static str] = &["tool", "releases", "tag"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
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
            0 => shed_record::fill(&mut slots.0.0, "tool", map),
            1 => shed_record::fill(&mut slots.0.1, "releases", map),
            2 => shed_record::fill(&mut slots.0.2, "tag", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            tool: shed_record::need(slots.0.0, "tool")?,
            releases: shed_record::need(slots.0.1, "releases")?,
            tag: shed_record::need(slots.0.2, "tag")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("tool", &self.tool)?;
        to.serialize_field("releases", &self.releases)?;
        to.serialize_field("tag", &self.tag)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Source: write, read);

impl shed_record::Record for Release {
    const NAME: &'static str = "Release";
    const KEYS: &'static [&'static str] = &["tag", "assets"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<BTreeMap<String, String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "tag", map),
            1 => shed_record::fill(&mut slots.0.1, "assets", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            tag: shed_record::need(slots.0.0, "tag")?,
            assets: shed_record::need(slots.0.1, "assets")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("tag", &self.tag)?;
        to.serialize_field("assets", &self.assets)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Release: write, read);

impl shed_record::Record for Stage {
    const NAME: &'static str = "Stage";
    const KEYS: &'static [&'static str] = &["source", "build", "dest"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Source>,
            ::core::option::Option<String>,
            ::core::option::Option<PathBuf>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "source", map),
            1 => shed_record::fill(&mut slots.0.1, "build", map),
            2 => shed_record::fill(&mut slots.0.2, "dest", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            source: shed_record::need(slots.0.0, "source")?,
            build: shed_record::need(slots.0.1, "build")?,
            dest: shed_record::need(slots.0.2, "dest")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("source", &self.source)?;
        to.serialize_field("build", &self.build)?;
        to.serialize_field("dest", &self.dest)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Stage: write, read);

impl shed_record::Record for Swap {
    const NAME: &'static str = "Swap";
    const KEYS: &'static [&'static str] = &["dest", "build"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "dest", map),
            1 => shed_record::fill(&mut slots.0.1, "build", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            dest: shed_record::need(slots.0.0, "dest")?,
            build: shed_record::need(slots.0.1, "build")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("dest", &self.dest)?;
        to.serialize_field("build", &self.build)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Swap: write, read);

impl shed_record::Record for Dest {
    const NAME: &'static str = "Dest";
    const KEYS: &'static [&'static str] = &["dest"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "dest", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            dest: shed_record::need(slots.0.0, "dest")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("dest", &self.dest)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Dest: write, read);

impl shed_record::Record for Install {
    const NAME: &'static str = "Install";
    const KEYS: &'static [&'static str] = &["live", "staged", "prev"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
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
            0 => shed_record::fill(&mut slots.0.0, "live", map),
            1 => shed_record::fill(&mut slots.0.1, "staged", map),
            2 => shed_record::fill(&mut slots.0.2, "prev", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            live: shed_record::need(slots.0.0, "live")?,
            staged: shed_record::need(slots.0.1, "staged")?,
            prev: shed_record::need(slots.0.2, "prev")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("live", &self.live)?;
        to.serialize_field("staged", &self.staged)?;
        to.serialize_field("prev", &self.prev)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Install: write, read);
