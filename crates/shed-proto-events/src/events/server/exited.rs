enum Kind {
    /// The program exited by itself.
    Exited {
        /// The exit status (128 + N for signal N).
        #[cfg_attr(false, null)]
        code: Option<i32>,
    },
}
