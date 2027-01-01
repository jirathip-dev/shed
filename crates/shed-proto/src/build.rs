//! The version, and the build a program gives itself.

use std::sync::OnceLock;

/// The shed version: the workspace's, which every crate of a release shares.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

static BUILD: OnceLock<(&str, &str)> = OnceLock::new();

const UNKNOWN: (&str, &str) = ("unknown", concat!(env!("CARGO_PKG_VERSION"), " (unknown)"));

/// Says which git commit this program was built from, and its `<semver> (<sha>)`; the first call counts. Only the
/// `shed` binary knows its commit, so no library waits for a build script that asks git.
pub fn set_build(build: &'static str, long_version: &'static str) {
    BUILD.set((build, long_version)).ok();
}

/// The git commit [`set_build`] gave, or `unknown`.
#[must_use]
pub fn build() -> &'static str {
    BUILD.get().unwrap_or(&UNKNOWN).0
}

/// `<semver> (<sha>)`, as `shed --version`, `shed hello` and the server's ready line print it.
#[must_use]
pub fn long_version() -> &'static str {
    BUILD.get().unwrap_or(&UNKNOWN).1
}
