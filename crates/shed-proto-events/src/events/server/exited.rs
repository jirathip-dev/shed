enum Kind {
    /// The program exited by itself.
    Exited {
        /// The exit status (128 + N for signal N).
        #[record(null)]
        code: Option<i32>,
    },
}
