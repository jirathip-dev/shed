- Releases and the nightly soak run as drover pipelines on our hosts (`.drover/pipelines/release.toml`, `soak.toml`);
  a release publishes only after the owner approves its run card, and `scripts/client-tag.sh --tag` replaces `--push`.
