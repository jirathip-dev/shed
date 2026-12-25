enum Kind {
    /// Before the start, the record's stale lock was removed from the agent's config folder.
    LockCleared {
        /// The lock's path.
        path: std::path::PathBuf,
        /// Its size in bytes.
        size: u64,
        /// Seconds since its last change.
        age_secs: u64,
    },
}
