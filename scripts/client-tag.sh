#!/bin/sh
# The client release tag for a commit (#267): client-v<PROTOCOL>.<n> when crates/shed-proto (or one of its
# parts), shed-record, shed-client, shed-catalog or shed-secrets changed since the newest client-v* tag reachable from it. Prints the tag, or why there is none;
# with --tag also makes it in this repo (the release pipeline's checkout shares the forge's refs, so the mirror push
# carries it). Usage: scripts/client-tag.sh [--tag] [<commit>] (default HEAD).
set -eu
make=
if [ "${1:-}" = --tag ]; then make=1; shift; fi
sha=$(git rev-parse --verify "${1:-HEAD}^{commit}")
p=$(git show "$sha:crates/shed-proto/src/lib.rs" | sed -n 's/^pub const PROTOCOL: u32 = \([0-9]*\);$/\1/p')
[ -n "$p" ] || { echo "client-tag: no PROTOCOL in crates/shed-proto/src/lib.rs at $sha" >&2; exit 1; }
last=$(git tag --list 'client-v*' --merged "$sha" --sort=-v:refname | head -n 1)
if [ -n "$last" ] && git diff --quiet "$last" "$sha" -- ":(glob)crates/shed-proto*/**" ":(glob)crates/shed-record*/**" crates/shed-client crates/shed-catalog crates/shed-secrets; then
  echo "no client change since $last"
  exit 0
fi
n=$(git tag --list "client-v$p.*" --sort=-v:refname | head -n 1 | sed 's/.*\.//')
tag="client-v$p.$((${n:--1} + 1))"
echo "$tag $sha"
[ -z "$make" ] || git tag "$tag" "$sha"
