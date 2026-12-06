#!/bin/sh
# release-test (#637): scripts/release-sums.sh and scripts/release-version.sh against a throwaway key and repo. The
# signed SHA256SUMS passes the documented ssh-keygen -Y verify and a changed one fails it; a key the signers file does
# not list, or no key, leaves no SHA256SUMS; a tag off the Cargo.toml version or off main fails. Only the tag pipeline
# needs SHED_RELEASE_KEY (#650): a merge run goes green without it.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "release-test: $*" >&2; exit 1; }
ssh-keygen -q -t ed25519 -N '' -C shed-release -f "$t/key"
ssh-keygen -q -t ed25519 -N '' -C other -f "$t/other"
echo "shed-release $(cut -d' ' -f1,2 "$t/key.pub")" > "$t/allowed_signers"
mkdir "$t/dist"
printf 'binary' > "$t/dist/shed-aarch64-apple-darwin"
printf 'script' > "$t/dist/shed-fake-link.py"
SHED_RELEASE_KEY=$(base64 < "$t/key" | tr -d '\n') sh "$root/scripts/release-sums.sh" "$t/dist" "$t/allowed_signers"
[ "$(cut -d' ' -f3 "$t/dist/SHA256SUMS")" = "$(printf 'shed-aarch64-apple-darwin\nshed-fake-link.py')" ] || fail "SHA256SUMS lists the wrong files"
(cd "$t/dist" && ssh-keygen -Y verify -f ../allowed_signers -I shed-release -n shed-release -s SHA256SUMS.sig < SHA256SUMS) || fail "the signature does not verify"
(cd "$t/dist" && sed 's/^./0/' SHA256SUMS > changed && ! ssh-keygen -Y verify -f ../allowed_signers -I shed-release -n shed-release -s SHA256SUMS.sig < changed) || fail "a changed SHA256SUMS verifies"
rm "$t/dist/changed"
! SHED_RELEASE_KEY=$(base64 < "$t/other" | tr -d '\n') sh "$root/scripts/release-sums.sh" "$t/dist" "$t/allowed_signers" || fail "an unlisted key signed"
[ ! -e "$t/dist/SHA256SUMS" ] && [ ! -e "$t/dist/SHA256SUMS.sig" ] || fail "a failed signing left SHA256SUMS"
! env -u SHED_RELEASE_KEY sh "$root/scripts/release-sums.sh" "$t/dist" "$t/allowed_signers" || fail "signed with no key"
[ ! -e "$t/dist/SHA256SUMS" ] || fail "no key left SHA256SUMS"

g() { git -C "$t/repo" -c user.name=t -c user.email=t@example.invalid "$@"; }
v() { (cd "$t/repo" && sh "$root/scripts/release-version.sh"); }
git init -q -b main "$t/repo"
printf '[workspace]\n\n[workspace.package]\nversion = "0.1.0"\n' > "$t/repo/Cargo.toml"
g add Cargo.toml && g commit -q -m one
[ -z "$(v)" ] || fail "no tag is not an internal build"
g tag v0.2.0
! v || fail "a tag off the Cargo.toml version passed"
g tag -d v0.2.0 >/dev/null && g tag v0.1.0
[ "$(v)" = v0.1.0 ] || fail "v0.1.0 on main did not pass"
g checkout -q -b side && g commit -q --allow-empty -m two && g tag -d v0.1.0 >/dev/null && g tag v0.1.0
! v || fail "a tag off main passed"
p="$root/.drover/pipelines"
! grep -q '"SHED_RELEASE_KEY"' "$p/release.toml" || fail "a merge run needs SHED_RELEASE_KEY"
grep -qx 'on = \["tag"\]' "$p/release-tag.toml" && grep -q '"SHED_RELEASE_KEY"' "$p/release-tag.toml" || fail "the tag pipeline does not sign SHA256SUMS"
echo "release-test: ok"
