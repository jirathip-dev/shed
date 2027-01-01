impl shed_record::Unit for TunnelState {
    const NAME: &'static str = "TunnelState";
    const WIRE: &'static [&'static str] = &["broken", "restored", "lost"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Broken),
            1 => ::core::option::Option::Some(Self::Restored),
            2 => ::core::option::Option::Some(Self::Lost),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Broken => (0, "broken"),
            Self::Restored => (1, "restored"),
            Self::Lost => (2, "lost"),
        }
    }
}
shed_record::codec!(TunnelState: write_unit, read_unit);

impl shed_record::Unit for TunnelBreak {
    const NAME: &'static str = "TunnelBreak";
    const WIRE: &'static [&'static str] = &["ended", "silent", "unreachable"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Ended),
            1 => ::core::option::Option::Some(Self::Silent),
            2 => ::core::option::Option::Some(Self::Unreachable),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Ended => (0, "ended"),
            Self::Silent => (1, "silent"),
            Self::Unreachable => (2, "unreachable"),
        }
    }
}
shed_record::codec!(TunnelBreak: write_unit, read_unit);
