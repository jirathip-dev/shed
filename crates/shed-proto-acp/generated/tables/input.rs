impl shed_record::Unit for SteerOutcome {
    const NAME: &'static str = "SteerOutcome";
    const WIRE: &'static [&'static str] = &["joined", "new_turn", "failed"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Joined),
            1 => ::core::option::Option::Some(Self::NewTurn),
            2 => ::core::option::Option::Some(Self::Failed),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Joined => (0, "joined"),
            Self::NewTurn => (1, "new_turn"),
            Self::Failed => (2, "failed"),
        }
    }
}
shed_record::codec!(SteerOutcome: write_unit, read_unit);
