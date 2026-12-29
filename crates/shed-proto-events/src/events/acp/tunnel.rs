enum Kind {
    /// The way from a cloud lane's machine to the model broke, works again, or is lost, which ends the lane.
    ///
    /// The agent of a cloud lane reaches its model through a tunnel to this host. shed asks the machine every 30 s
    /// whether it still does, and sends an event only when that changed, never with an address or an account.
    Tunnel {
        /// What became of it.
        state: crate::TunnelState,
        /// How it broke; absent on `restored`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<crate::TunnelBreak>,
        /// When shed saw it, in milliseconds since the Unix epoch.
        at_ms: u64,
    },
}
