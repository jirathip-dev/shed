- All 12 shed crates go to crates.io on each release, the program as `shed-cli` (its binary is still `shed`), so
  `cargo install --locked shed-cli` builds shed from source; the signed release with `shed self-update` stays the
  recommended install. Build it with `-p shed-cli` where `-p shed` was used (docs/releases/crates.md).
