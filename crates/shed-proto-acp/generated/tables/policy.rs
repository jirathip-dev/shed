impl shed_record::Unit for Policy {
    const NAME: &'static str = "Policy";
    const WIRE: &'static [&'static str] = &["allow", "deny", "ask", "judge"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Allow),
            1 => ::core::option::Option::Some(Self::Deny),
            2 => ::core::option::Option::Some(Self::Ask),
            3 => ::core::option::Option::Some(Self::Judge),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Allow => (0, "allow"),
            Self::Deny => (1, "deny"),
            Self::Ask => (2, "ask"),
            Self::Judge => (3, "judge"),
        }
    }
}
shed_record::codec!(Policy: write_unit, read_unit);
