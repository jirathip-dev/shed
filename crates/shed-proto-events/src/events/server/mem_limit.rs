enum Kind {
    /// The process tree passed its memory limit.
    #[serde(rename = "mem-limit")]
    MemLimit {
        /// The limit, in MB.
        limit_mb: u64,
        /// The process over it: the largest the agent started, or the agent's own when it started none.
        process: String,
        /// Its memory, in MB.
        rss_mb: u64,
        /// `kernel` (the terminal's scope) or `shed` (the sampler) ended it; `none`: the agent's own, only reported.
        ended_by: String,
    },
}
