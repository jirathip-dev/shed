#!/bin/sh
# release-sums DIR [SIGNERS] (#637): write DIR/SHA256SUMS over every other file in DIR, sign it into DIR/SHA256SUMS.sig
# with ssh-keygen -Y sign (namespace shed-release) and the base64 OpenSSH private key in SHED_RELEASE_KEY, then verify
# it against SIGNERS (default release/allowed_signers). Any failure removes both files and exits non-zero.
set -eu
d=$(cd "${1:?usage: release-sums.sh DIR [SIGNERS]}" && pwd)
signers=$(cd "$(dirname "${2:-release/allowed_signers}")" && pwd)/$(basename "${2:-release/allowed_signers}")
: "${SHED_RELEASE_KEY:?}"
tmp=$(mktemp -d)
ok=
trap 'rm -rf "$tmp"; [ -n "$ok" ] || rm -f "$d/SHA256SUMS" "$d/SHA256SUMS.sig"' EXIT
printf %s "$SHED_RELEASE_KEY" | base64 --decode > "$tmp/key"
chmod 600 "$tmp/key"
cd "$d"
rm -f SHA256SUMS SHA256SUMS.sig
files=$(ls | LC_ALL=C sort)
[ -n "$files" ] || { echo "release-sums: nothing in $d to sum" >&2; exit 1; }
if command -v sha256sum >/dev/null 2>&1; then sum="sha256sum"; else sum="shasum -a 256"; fi
# shellcheck disable=SC2086
$sum $files > "$tmp/SHA256SUMS"
mv "$tmp/SHA256SUMS" SHA256SUMS
ssh-keygen -Y sign -q -f "$tmp/key" -n shed-release SHA256SUMS
ssh-keygen -Y verify -f "$signers" -I shed-release -n shed-release -s SHA256SUMS.sig < SHA256SUMS
ok=1
cat SHA256SUMS
