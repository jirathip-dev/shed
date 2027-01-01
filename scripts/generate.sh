#!/bin/sh
# The generated files in .drover/arch.toml: the crates' generated/ folders (crates/shed-gen), CHANGELOG.md's Unreleased section from changelog.d/, then
# docs/protocol.md, docs/shed.openrpc.json and docs/acp/record-keys.md, then docs/flows.md from crates/shed-proto-flow/flows/, then the script engine's counts of its fixed scripts
# (crates/shed-script/tests/perf/counts.json), then the goldens the CLI, ACP, server and machines tests write
# (crates/shed/tests/golden/, their `golden.rs` and the ACP replays), then Cargo.lock from the manifests, then
# docs/commands.md's table from docs/commands/, then docs/README.md's link lists from the docs pages' titles.
set -eu
cd "$(dirname "$0")/.."
SHED_BLESS=1 cargo nextest run -p shed-gen --locked --test units generated::
python3 -I scripts/changelog.py
SHED_BLESS=1 cargo nextest run -p shed-proto --features schema --locked --test protocol_doc
SHED_BLESS=1 cargo nextest run -p shed-proto-flow --locked --test units flows::flows_md
SHED_BLESS=1 cargo nextest run -p shed-script --locked --test it perf::counts
SHED_BLESS=1 cargo nextest run -p shed-cli --locked --test it -- golden:: replay::
cargo metadata --format-version 1 > /dev/null
python3 -I scripts/commands.py
python3 -I scripts/docs-index.py
