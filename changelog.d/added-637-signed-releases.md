- Tagged, signed releases (#637): a `v<semver>` tag on main that matches the `Cargo.toml` version runs the release
  pipeline, which signs `SHA256SUMS` into `SHA256SUMS.sig` with `ssh-keygen -Y sign` (namespace `shed-release`).
  Check a release with `ssh-keygen -Y verify -f release/allowed_signers -I shed-release -n shed-release -s
  SHA256SUMS.sig < SHA256SUMS`. A tag off the version, or a failed signing, publishes nothing.
