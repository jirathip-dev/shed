#!/bin/sh
# Publishes the 12 shed crates to crates.io in dependency order, each after every crate it depends on (#640, #673, #675, #691,
# docs/releases/crates.md): the GitLab job on a v<semver> tag.
# A version already on crates.io is skipped, so a re-run publishes nothing twice. The token is crates.io trusted
# publishing's: the job's OIDC id token (CRATES_IO_ID_TOKEN, audience crates.io) traded for a short-lived token, revoked at exit.
set -eu
api=https://crates.io/api/v1
agent="shed-publish (https://gitlab.com/guyjrt/shed)"

version() { id=$(cargo pkgid --locked -p "$1"); echo "${id##*[#@]}"; }

on_crates_io() {
  code=$(curl -sS -o /dev/null -w '%{http_code}' -A "$agent" "$api/crates/$1/$2")
  case $code in
    200) return 0 ;;
    404) return 1 ;;
    *) echo "crates.io answered $code for $1 $2" >&2; exit 1 ;;
  esac
}

revoke() { curl -fsS -X DELETE -A "$agent" -H "Authorization: Bearer $CARGO_REGISTRY_TOKEN" "$api/trusted_publishing/tokens" >/dev/null || true; }

login() {
  [ -n "${CARGO_REGISTRY_TOKEN:-}" ] && return 0
  : "${CRATES_IO_ID_TOKEN:?no id token: the job needs id_tokens CRATES_IO_ID_TOKEN with aud crates.io}"
  answer=$(curl -sS -w '\n%{http_code}' -X POST -A "$agent" -H 'Content-Type: application/json' \
    -d "{\"jwt\":\"$CRATES_IO_ID_TOKEN\"}" "$api/trusted_publishing/tokens")
  code=$(printf '%s' "$answer" | tail -n 1)
  answer=$(printf '%s' "$answer" | sed '$d')
  [ "$code" = 200 ] || { echo "crates.io refused the token exchange: HTTP $code: $answer" >&2; exit 1; }
  CARGO_REGISTRY_TOKEN=$(printf '%s' "$answer" | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')
  [ -n "$CARGO_REGISTRY_TOKEN" ] || { echo "crates.io gave no token" >&2; exit 1; }
  export CARGO_REGISTRY_TOKEN
  trap revoke EXIT
}

crates="shed-tools shed-proto shed-core shed-pattern shed-secrets shed-skills shed-client shed-catalog shed-search shed-script shed-accounts shed-server shed-cli"

for crate in $crates; do
  v=$(version "$crate")
  if on_crates_io "$crate" "$v"; then
    echo "$crate $v is on crates.io already: skipped"
    continue
  fi
  login
  cargo publish --locked -p "$crate"
  echo "$crate $v published"
done
