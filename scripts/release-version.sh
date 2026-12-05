#!/bin/sh
# release-version (#637): print the v<semver> tag at HEAD, checked. No v tag is an internal build: it prints nothing.
# A v tag must name the workspace Cargo.toml version and sit on main; else it fails and the run publishes nothing.
set -eu
tags=$(git tag --points-at HEAD --list 'v*')
[ -n "$tags" ] || exit 0
v=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
for t in $tags; do
  [ "$t" = "v$v" ] || { echo "release-version: tag $t is not v$v, the Cargo.toml version" >&2; exit 1; }
done
git merge-base --is-ancestor HEAD refs/heads/main || { echo "release-version: v$v is not on main" >&2; exit 1; }
echo "v$v"
