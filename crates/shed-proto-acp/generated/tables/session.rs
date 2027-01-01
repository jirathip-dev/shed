impl shed_record::Record for AcpSession {
    const NAME: &'static str = "AcpSession";
    const KEYS: &'static [&'static str] = &["id", "driver", "model", "models", "model_used", "mode", "modes", "effort", "effort_live", "policy", "policy_live", "takes_questions", "questions", "mcp_servers", "commands", "usage", "turn_ended", "cache_lifetime", "cache_likely", "ready_ms", "first_token_ms", "stats", "capabilities"];
    const FIELDS: usize = 23;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<[String; 2]>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<[String; 3]>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<Policy>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
        ),
        (
            ::core::option::Option<Vec<Question>>,
            ::core::option::Option<Vec<Value>>,
            ::core::option::Option<Vec<[String; 3]>>,
            ::core::option::Option<Option<AcpUsage>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<AcpStats>>,
            ::core::option::Option<Capabilities>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "driver", map),
            2 => shed_record::fill(&mut slots.0.2, "model", map),
            3 => shed_record::fill(&mut slots.0.3, "models", map),
            4 => shed_record::fill(&mut slots.0.4, "model_used", map),
            5 => shed_record::fill(&mut slots.0.5, "mode", map),
            6 => shed_record::fill(&mut slots.0.6, "modes", map),
            7 => shed_record::fill(&mut slots.0.7, "effort", map),
            8 => shed_record::fill(&mut slots.0.8, "effort_live", map),
            9 => shed_record::fill(&mut slots.0.9, "policy", map),
            10 => shed_record::fill(&mut slots.0.10, "policy_live", map),
            11 => shed_record::fill(&mut slots.0.11, "takes_questions", map),
            12 => shed_record::fill(&mut slots.1.0, "questions", map),
            13 => shed_record::fill(&mut slots.1.1, "mcp_servers", map),
            14 => shed_record::fill(&mut slots.1.2, "commands", map),
            15 => shed_record::fill(&mut slots.1.3, "usage", map),
            16 => shed_record::fill(&mut slots.1.4, "turn_ended", map),
            17 => shed_record::fill(&mut slots.1.5, "cache_lifetime", map),
            18 => shed_record::fill(&mut slots.1.6, "cache_likely", map),
            19 => shed_record::fill(&mut slots.1.7, "ready_ms", map),
            20 => shed_record::fill(&mut slots.1.8, "first_token_ms", map),
            21 => shed_record::fill(&mut slots.1.9, "stats", map),
            22 => shed_record::fill(&mut slots.1.10, "capabilities", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            driver: slots.0.1.unwrap_or_default(),
            model: shed_record::need(slots.0.2, "model")?,
            models: slots.0.3.unwrap_or_default(),
            model_used: shed_record::need(slots.0.4, "model_used")?,
            mode: shed_record::need(slots.0.5, "mode")?,
            modes: slots.0.6.unwrap_or_default(),
            effort: shed_record::need(slots.0.7, "effort")?,
            effort_live: slots.0.8.unwrap_or_default(),
            policy: shed_record::need(slots.0.9, "policy")?,
            policy_live: slots.0.10.unwrap_or_default(),
            takes_questions: slots.0.11.unwrap_or_default(),
            questions: slots.1.0.unwrap_or_default(),
            mcp_servers: slots.1.1.unwrap_or_default(),
            commands: slots.1.2.unwrap_or_default(),
            usage: shed_record::need(slots.1.3, "usage")?,
            turn_ended: shed_record::need(slots.1.4, "turn_ended")?,
            cache_lifetime: shed_record::need(slots.1.5, "cache_lifetime")?,
            cache_likely: shed_record::need(slots.1.6, "cache_likely")?,
            ready_ms: shed_record::need(slots.1.7, "ready_ms")?,
            first_token_ms: shed_record::need(slots.1.8, "first_token_ms")?,
            stats: shed_record::need(slots.1.9, "stats")?,
            capabilities: slots.1.10.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(!String::is_empty(&self.driver))
            + usize::from(self.model.is_some())
            + usize::from(!Vec::is_empty(&self.models))
            + usize::from(self.model_used.is_some())
            + usize::from(self.mode.is_some())
            + usize::from(!Vec::is_empty(&self.modes))
            + usize::from(self.effort.is_some())
            + usize::from(!std::ops::Not::not(&self.effort_live))
            + usize::from(self.policy.is_some())
            + usize::from(!std::ops::Not::not(&self.policy_live))
            + usize::from(!std::ops::Not::not(&self.takes_questions))
            + usize::from(!Vec::is_empty(&self.questions))
            + usize::from(!Vec::is_empty(&self.mcp_servers))
            + usize::from(!Vec::is_empty(&self.commands))
            + usize::from(self.usage.is_some())
            + usize::from(self.turn_ended.is_some())
            + usize::from(self.cache_lifetime.is_some())
            + usize::from(self.cache_likely.is_some())
            + usize::from(self.ready_ms.is_some())
            + usize::from(self.first_token_ms.is_some())
            + usize::from(self.stats.is_some())
            + usize::from(!Capabilities::is_unknown(&self.capabilities))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        if !String::is_empty(&self.driver) {
            to.serialize_field("driver", &self.driver)?;
        }
        if self.model.is_some() {
            to.serialize_field("model", &self.model)?;
        }
        if !Vec::is_empty(&self.models) {
            to.serialize_field("models", &self.models)?;
        }
        if self.model_used.is_some() {
            to.serialize_field("model_used", &self.model_used)?;
        }
        if self.mode.is_some() {
            to.serialize_field("mode", &self.mode)?;
        }
        if !Vec::is_empty(&self.modes) {
            to.serialize_field("modes", &self.modes)?;
        }
        if self.effort.is_some() {
            to.serialize_field("effort", &self.effort)?;
        }
        if !std::ops::Not::not(&self.effort_live) {
            to.serialize_field("effort_live", &self.effort_live)?;
        }
        if self.policy.is_some() {
            to.serialize_field("policy", &self.policy)?;
        }
        if !std::ops::Not::not(&self.policy_live) {
            to.serialize_field("policy_live", &self.policy_live)?;
        }
        if !std::ops::Not::not(&self.takes_questions) {
            to.serialize_field("takes_questions", &self.takes_questions)?;
        }
        if !Vec::is_empty(&self.questions) {
            to.serialize_field("questions", &self.questions)?;
        }
        if !Vec::is_empty(&self.mcp_servers) {
            to.serialize_field("mcp_servers", &self.mcp_servers)?;
        }
        if !Vec::is_empty(&self.commands) {
            to.serialize_field("commands", &self.commands)?;
        }
        if self.usage.is_some() {
            to.serialize_field("usage", &self.usage)?;
        }
        if self.turn_ended.is_some() {
            to.serialize_field("turn_ended", &self.turn_ended)?;
        }
        if self.cache_lifetime.is_some() {
            to.serialize_field("cache_lifetime", &self.cache_lifetime)?;
        }
        if self.cache_likely.is_some() {
            to.serialize_field("cache_likely", &self.cache_likely)?;
        }
        if self.ready_ms.is_some() {
            to.serialize_field("ready_ms", &self.ready_ms)?;
        }
        if self.first_token_ms.is_some() {
            to.serialize_field("first_token_ms", &self.first_token_ms)?;
        }
        if self.stats.is_some() {
            to.serialize_field("stats", &self.stats)?;
        }
        if !Capabilities::is_unknown(&self.capabilities) {
            to.serialize_field("capabilities", &self.capabilities)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AcpSession: write, read);

impl shed_record::Record for AcpStats {
    const NAME: &'static str = "AcpStats";
    const KEYS: &'static [&'static str] = &["turns", "turn", "total"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<TurnTime>,
            ::core::option::Option<TurnTime>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "turns", map),
            1 => shed_record::fill(&mut slots.0.1, "turn", map),
            2 => shed_record::fill(&mut slots.0.2, "total", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            turns: shed_record::need(slots.0.0, "turns")?,
            turn: shed_record::need(slots.0.1, "turn")?,
            total: shed_record::need(slots.0.2, "total")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("turns", &self.turns)?;
        to.serialize_field("turn", &self.turn)?;
        to.serialize_field("total", &self.total)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AcpStats: write, read);

impl shed_record::Record for TurnTime {
    const NAME: &'static str = "TurnTime";
    const KEYS: &'static [&'static str] = &["generating_ms", "tools_ms", "waiting_ms", "output_rate"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "generating_ms", map),
            1 => shed_record::fill(&mut slots.0.1, "tools_ms", map),
            2 => shed_record::fill(&mut slots.0.2, "waiting_ms", map),
            3 => shed_record::fill(&mut slots.0.3, "output_rate", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            generating_ms: shed_record::need(slots.0.0, "generating_ms")?,
            tools_ms: shed_record::need(slots.0.1, "tools_ms")?,
            waiting_ms: shed_record::need(slots.0.2, "waiting_ms")?,
            output_rate: shed_record::need(slots.0.3, "output_rate")?,
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.output_rate.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("generating_ms", &self.generating_ms)?;
        to.serialize_field("tools_ms", &self.tools_ms)?;
        to.serialize_field("waiting_ms", &self.waiting_ms)?;
        if self.output_rate.is_some() {
            to.serialize_field("output_rate", &self.output_rate)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TurnTime: write, read);
