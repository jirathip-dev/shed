impl shed_record::Record for Question {
    const NAME: &'static str = "Question";
    const KEYS: &'static [&'static str] = &["id", "message", "title", "description", "tool_call", "fields"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<QuestionField>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "message", map),
            2 => shed_record::fill(&mut slots.0.2, "title", map),
            3 => shed_record::fill(&mut slots.0.3, "description", map),
            4 => shed_record::fill(&mut slots.0.4, "tool_call", map),
            5 => shed_record::fill(&mut slots.0.5, "fields", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            message: shed_record::need(slots.0.1, "message")?,
            title: shed_record::need(slots.0.2, "title")?,
            description: shed_record::need(slots.0.3, "description")?,
            tool_call: shed_record::need(slots.0.4, "tool_call")?,
            fields: slots.0.5.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.title.is_some())
            + usize::from(self.description.is_some())
            + usize::from(self.tool_call.is_some())
            + usize::from(!Vec::is_empty(&self.fields))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("message", &self.message)?;
        if self.title.is_some() {
            to.serialize_field("title", &self.title)?;
        }
        if self.description.is_some() {
            to.serialize_field("description", &self.description)?;
        }
        if self.tool_call.is_some() {
            to.serialize_field("tool_call", &self.tool_call)?;
        }
        if !Vec::is_empty(&self.fields) {
            to.serialize_field("fields", &self.fields)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Question: write, read);

impl shed_record::Record for QuestionField {
    const NAME: &'static str = "QuestionField";
    const KEYS: &'static [&'static str] = &["id", "kind", "title", "description", "required", "options", "default", "min", "max", "pattern", "format", "meta", "schema"];
    const FIELDS: usize = 13;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Vec<QuestionOption>>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<Number>>,
            ::core::option::Option<Option<Number>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Value>>,
        ),
        (
            ::core::option::Option<Option<Value>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "kind", map),
            2 => shed_record::fill(&mut slots.0.2, "title", map),
            3 => shed_record::fill(&mut slots.0.3, "description", map),
            4 => shed_record::fill(&mut slots.0.4, "required", map),
            5 => shed_record::fill(&mut slots.0.5, "options", map),
            6 => shed_record::fill(&mut slots.0.6, "default", map),
            7 => shed_record::fill(&mut slots.0.7, "min", map),
            8 => shed_record::fill(&mut slots.0.8, "max", map),
            9 => shed_record::fill(&mut slots.0.9, "pattern", map),
            10 => shed_record::fill(&mut slots.0.10, "format", map),
            11 => shed_record::fill(&mut slots.0.11, "meta", map),
            12 => shed_record::fill(&mut slots.1.0, "schema", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            kind: shed_record::need(slots.0.1, "kind")?,
            title: shed_record::need(slots.0.2, "title")?,
            description: shed_record::need(slots.0.3, "description")?,
            required: slots.0.4.unwrap_or_default(),
            options: slots.0.5.unwrap_or_default(),
            default: shed_record::need(slots.0.6, "default")?,
            min: shed_record::need(slots.0.7, "min")?,
            max: shed_record::need(slots.0.8, "max")?,
            pattern: shed_record::need(slots.0.9, "pattern")?,
            format: shed_record::need(slots.0.10, "format")?,
            meta: shed_record::need(slots.0.11, "meta")?,
            schema: shed_record::need(slots.1.0, "schema")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.title.is_some())
            + usize::from(self.description.is_some())
            + usize::from(!std::ops::Not::not(&self.required))
            + usize::from(!Vec::is_empty(&self.options))
            + usize::from(self.default.is_some())
            + usize::from(self.min.is_some())
            + usize::from(self.max.is_some())
            + usize::from(self.pattern.is_some())
            + usize::from(self.format.is_some())
            + usize::from(self.meta.is_some())
            + usize::from(self.schema.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("kind", &self.kind)?;
        if self.title.is_some() {
            to.serialize_field("title", &self.title)?;
        }
        if self.description.is_some() {
            to.serialize_field("description", &self.description)?;
        }
        if !std::ops::Not::not(&self.required) {
            to.serialize_field("required", &self.required)?;
        }
        if !Vec::is_empty(&self.options) {
            to.serialize_field("options", &self.options)?;
        }
        if self.default.is_some() {
            to.serialize_field("default", &self.default)?;
        }
        if self.min.is_some() {
            to.serialize_field("min", &self.min)?;
        }
        if self.max.is_some() {
            to.serialize_field("max", &self.max)?;
        }
        if self.pattern.is_some() {
            to.serialize_field("pattern", &self.pattern)?;
        }
        if self.format.is_some() {
            to.serialize_field("format", &self.format)?;
        }
        if self.meta.is_some() {
            to.serialize_field("meta", &self.meta)?;
        }
        if self.schema.is_some() {
            to.serialize_field("schema", &self.schema)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(QuestionField: write, read);

impl shed_record::Record for QuestionOption {
    const NAME: &'static str = "QuestionOption";
    const KEYS: &'static [&'static str] = &["value", "title", "description"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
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
            0 => shed_record::fill(&mut slots.0.0, "value", map),
            1 => shed_record::fill(&mut slots.0.1, "title", map),
            2 => shed_record::fill(&mut slots.0.2, "description", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            value: shed_record::need(slots.0.0, "value")?,
            title: shed_record::need(slots.0.1, "title")?,
            description: shed_record::need(slots.0.2, "description")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.description.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("value", &self.value)?;
        to.serialize_field("title", &self.title)?;
        if self.description.is_some() {
            to.serialize_field("description", &self.description)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(QuestionOption: write, read);

impl shed_record::Unit for AnswerAction {
    const NAME: &'static str = "AnswerAction";
    const WIRE: &'static [&'static str] = &["accept", "decline", "cancel"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Accept),
            1 => ::core::option::Option::Some(Self::Decline),
            2 => ::core::option::Option::Some(Self::Cancel),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Accept => (0, "accept"),
            Self::Decline => (1, "decline"),
            Self::Cancel => (2, "cancel"),
        }
    }
}
shed_record::codec!(AnswerAction: write_unit, read_unit);

impl shed_record::Record for AnswerParams {
    const NAME: &'static str = "AnswerParams";
    const KEYS: &'static [&'static str] = &["name", "request", "action", "content"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<AnswerAction>,
            ::core::option::Option<Map<String, Value>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "request", map),
            2 => shed_record::fill(&mut slots.0.2, "action", map),
            3 => shed_record::fill(&mut slots.0.3, "content", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            request: shed_record::need(slots.0.1, "request")?,
            action: shed_record::need(slots.0.2, "action")?,
            content: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.request.is_some())
            + usize::from(!Map::is_empty(&self.content))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.request.is_some() {
            to.serialize_field("request", &self.request)?;
        }
        to.serialize_field("action", &self.action)?;
        if !Map::is_empty(&self.content) {
            to.serialize_field("content", &self.content)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AnswerParams: write, read);
