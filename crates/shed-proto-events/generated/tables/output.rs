impl shed_record::Record for ToolOutput {
    const NAME: &'static str = "ToolOutput";
    const KEYS: &'static [&'static str] = &["text", "cut"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "text", map),
            1 => shed_record::fill(&mut slots.0.1, "cut", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            text: shed_record::need(slots.0.0, "text")?,
            cut: shed_record::need(slots.0.1, "cut")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.cut.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("text", &self.text)?;
        if self.cut.is_some() {
            to.serialize_field("cut", &self.cut)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ToolOutput: write, read);
