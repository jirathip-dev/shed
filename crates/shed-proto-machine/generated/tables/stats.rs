impl shed_record::Record for StatsParams {
    const NAME: &'static str = "StatsParams";
    const KEYS: &'static [&'static str] = &["since", "top", "machine"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u32>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "since", map),
            1 => shed_record::fill(&mut slots.0.1, "top", map),
            2 => shed_record::fill(&mut slots.0.2, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            since: shed_record::need(slots.0.0, "since")?,
            top: shed_record::need(slots.0.1, "top")?,
            machine: shed_record::need(slots.0.2, "machine")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.since.is_some())
            + usize::from(self.top.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.since.is_some() {
            to.serialize_field("since", &self.since)?;
        }
        if self.top.is_some() {
            to.serialize_field("top", &self.top)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(StatsParams: write, read);

impl shed_record::Record for Proc {
    const NAME: &'static str = "Proc";
    const KEYS: &'static [&'static str] = &["pid", "ppid", "depth", "cpu_pct", "cpu_ms", "rss_mb", "elapsed_s", "command", "terminal", "own"];
    const FIELDS: usize = 10;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<i32>,
            ::core::option::Option<i32>,
            ::core::option::Option<u32>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "pid", map),
            1 => shed_record::fill(&mut slots.0.1, "ppid", map),
            2 => shed_record::fill(&mut slots.0.2, "depth", map),
            3 => shed_record::fill(&mut slots.0.3, "cpu_pct", map),
            4 => shed_record::fill(&mut slots.0.4, "cpu_ms", map),
            5 => shed_record::fill(&mut slots.0.5, "rss_mb", map),
            6 => shed_record::fill(&mut slots.0.6, "elapsed_s", map),
            7 => shed_record::fill(&mut slots.0.7, "command", map),
            8 => shed_record::fill(&mut slots.0.8, "terminal", map),
            9 => shed_record::fill(&mut slots.0.9, "own", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            pid: shed_record::need(slots.0.0, "pid")?,
            ppid: shed_record::need(slots.0.1, "ppid")?,
            depth: shed_record::need(slots.0.2, "depth")?,
            cpu_pct: shed_record::need(slots.0.3, "cpu_pct")?,
            cpu_ms: slots.0.4.unwrap_or_default(),
            rss_mb: shed_record::need(slots.0.5, "rss_mb")?,
            elapsed_s: shed_record::need(slots.0.6, "elapsed_s")?,
            command: shed_record::need(slots.0.7, "command")?,
            terminal: shed_record::need(slots.0.8, "terminal")?,
            own: slots.0.9.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        9
            + usize::from(self.terminal.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("pid", &self.pid)?;
        to.serialize_field("ppid", &self.ppid)?;
        to.serialize_field("depth", &self.depth)?;
        to.serialize_field("cpu_pct", &self.cpu_pct)?;
        to.serialize_field("cpu_ms", &self.cpu_ms)?;
        to.serialize_field("rss_mb", &self.rss_mb)?;
        to.serialize_field("elapsed_s", &self.elapsed_s)?;
        to.serialize_field("command", &self.command)?;
        if self.terminal.is_some() {
            to.serialize_field("terminal", &self.terminal)?;
        }
        to.serialize_field("own", &self.own)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Proc: write, read);

impl shed_record::Record for Sample {
    const NAME: &'static str = "Sample";
    const KEYS: &'static [&'static str] = &["at", "load_per_cpu", "mem_pressure_pct", "mem_level", "mem_free_mb", "mem_total_mb", "swap_used_mb", "swap_out_pages", "disk_free_mb", "disk_total_mb", "cpus", "uptime_s", "terminals"];
    const FIELDS: usize = 13;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<f64>,
            ::core::option::Option<u64>,
            ::core::option::Option<Option<MemLevel>>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
        ),
        (
            ::core::option::Option<BTreeMap<String, u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "at", map),
            1 => shed_record::fill(&mut slots.0.1, "load_per_cpu", map),
            2 => shed_record::fill(&mut slots.0.2, "mem_pressure_pct", map),
            3 => shed_record::fill(&mut slots.0.3, "mem_level", map),
            4 => shed_record::fill(&mut slots.0.4, "mem_free_mb", map),
            5 => shed_record::fill(&mut slots.0.5, "mem_total_mb", map),
            6 => shed_record::fill(&mut slots.0.6, "swap_used_mb", map),
            7 => shed_record::fill(&mut slots.0.7, "swap_out_pages", map),
            8 => shed_record::fill(&mut slots.0.8, "disk_free_mb", map),
            9 => shed_record::fill(&mut slots.0.9, "disk_total_mb", map),
            10 => shed_record::fill(&mut slots.0.10, "cpus", map),
            11 => shed_record::fill(&mut slots.0.11, "uptime_s", map),
            12 => shed_record::fill(&mut slots.1.0, "terminals", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            at: shed_record::need(slots.0.0, "at")?,
            load_per_cpu: shed_record::need(slots.0.1, "load_per_cpu")?,
            mem_pressure_pct: shed_record::need(slots.0.2, "mem_pressure_pct")?,
            mem_level: shed_record::need(slots.0.3, "mem_level")?,
            mem_free_mb: slots.0.4.unwrap_or_default(),
            mem_total_mb: slots.0.5.unwrap_or_default(),
            swap_used_mb: shed_record::need(slots.0.6, "swap_used_mb")?,
            swap_out_pages: slots.0.7.unwrap_or_default(),
            disk_free_mb: shed_record::need(slots.0.8, "disk_free_mb")?,
            disk_total_mb: slots.0.9.unwrap_or_default(),
            cpus: shed_record::need(slots.0.10, "cpus")?,
            uptime_s: shed_record::need(slots.0.11, "uptime_s")?,
            terminals: shed_record::need(slots.1.0, "terminals")?,
        })
    }

    fn count(&self) -> usize {
        13
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("at", &self.at)?;
        to.serialize_field("load_per_cpu", &self.load_per_cpu)?;
        to.serialize_field("mem_pressure_pct", &self.mem_pressure_pct)?;
        to.serialize_field("mem_level", &self.mem_level)?;
        to.serialize_field("mem_free_mb", &self.mem_free_mb)?;
        to.serialize_field("mem_total_mb", &self.mem_total_mb)?;
        to.serialize_field("swap_used_mb", &self.swap_used_mb)?;
        to.serialize_field("swap_out_pages", &self.swap_out_pages)?;
        to.serialize_field("disk_free_mb", &self.disk_free_mb)?;
        to.serialize_field("disk_total_mb", &self.disk_total_mb)?;
        to.serialize_field("cpus", &self.cpus)?;
        to.serialize_field("uptime_s", &self.uptime_s)?;
        to.serialize_field("terminals", &self.terminals)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Sample: write, read);

impl shed_record::Unit for MemLevel {
    const NAME: &'static str = "MemLevel";
    const WIRE: &'static [&'static str] = &["normal", "warn", "critical"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Normal),
            1 => ::core::option::Option::Some(Self::Warn),
            2 => ::core::option::Option::Some(Self::Critical),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Normal => (0, "normal"),
            Self::Warn => (1, "warn"),
            Self::Critical => (2, "critical"),
        }
    }
}
shed_record::codec!(MemLevel: write_unit, read_unit);
