#!/bin/sh
# Publishes every workspace crate to crates.io (#640, #673, #675, #691, #745, #757, docs/releases/crates.md): the release
# workflow's crates job. The members are read from crates/*/Cargo.toml, all but one marked `publish = false`, and cargo orders them by dependency in one publish.
# A version already on crates.io is skipped, so a re-run publishes nothing twice. CARGO_REGISTRY_TOKEN is crates.io trusted
# publishing's short-lived token from rust-lang/crates-io-auth-action, which revokes it when the job ends.
set -eu
api=https://crates.io/api/v1
agent="shed-publish (https://github.com/jirathip-dev/shed)"

version() { id=$(cargo pkgid --locked -p "$1"); echo "${id##*[#@]}"; }

on_crates_io() {
  code=$(curl -sS -o /dev/null -w '%{http_code}' -A "$agent" "$api/crates/$1/$2")
  case $code in
    200) return 0 ;;
    404) return 1 ;;
    *) echo "crates.io answered $code for $1 $2" >&2; exit 1 ;;
  esac
}

cd "$(dirname "$0")/.."
members=$(grep -L '^publish = false' crates/*/Cargo.toml | xargs awk -F'"' '/^name = /{print $2; nextfile}')
[ -n "$members" ] || { echo "no crate manifests under crates/" >&2; exit 1; }
todo=
for crate in $members; do
  v=$(version "$crate")
  if on_crates_io "$crate" "$v"; then
    echo "$crate $v is on crates.io already: skipped"
  else
    todo="$todo -p $crate"
  fi
done
[ -n "$todo" ] || { echo "every crate is on crates.io already"; exit 0; }
: "${CARGO_REGISTRY_TOKEN:?no token: the job passes the token of rust-lang/crates-io-auth-action in CARGO_REGISTRY_TOKEN}"
cargo publish --locked $todo
