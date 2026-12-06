#!/bin/sh
# gitlab-release-test (#658): scripts/gitlab-release.sh against a fake forge folder, a stub curl (the package registry
# and releases API), a stub release-cli that only creates, and a stub sleep (no real waiting). It checks the 30 min wait and its
# timeout, the byte-for-byte upload of every file with CI_JOB_TOKEN, one link per file with its type, the CHANGELOG
# notes, a rerun leaving one release with no duplicate link, and a missing tool failing first.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "gitlab-release-test: $*" >&2; exit 1; }
mkdir -p "$t/bin" "$t/registry" "$t/repo" "$t/fakehome"
cat > "$t/bin/curl" <<'EOF'
#!/bin/sh
echo "$*" | tr '\n' ' ' >> "$T/curl.log" && echo >> "$T/curl.log"
up= url= link=
while [ $# -gt 0 ]; do
	case "$1" in
	--upload-file) up=$2; shift ;;
	--data-urlencode) case "$2" in url=*) link=${2#url=} ;; name=* | link_type=*) echo "$2" >> "$T/link-fields" ;; esac; shift ;;
	http*) url=$1 ;;
	esac
	shift
done
tag=$(echo "$url" | sed 's|.*/releases/||; s|/.*||')
if [ -n "$up" ]; then
	cp "$up" "$T/registry/${url##*/}"
elif [ -n "$link" ]; then
	[ -e "$T/release-$tag" ] || { echo '{"message":"404 Not Found"}'; exit 22; }
	echo "$link" >> "$T/links-$tag"
elif [ -e "$T/release-$tag" ]; then
	printf '{"tag_name":"%s","assets":{"links":[' "$tag"
	[ ! -e "$T/links-$tag" ] || sed 's/.*/{"url":"&"},/' "$T/links-$tag"
	printf ']}}\n200'
else
	printf '{"message":"404 Not Found"}\n404'
fi
EOF
cat > "$t/bin/release-cli" <<'EOF'
#!/bin/sh
echo "$*" >> "$T/release-cli.log"
[ "$1" = create ] || { echo "release-cli: no such command $1" >&2; exit 1; }
shift
tag= desc=
while [ $# -gt 0 ]; do case "$1" in --tag-name) tag=$2; shift ;; --description) desc=$2; shift ;; esac; shift; done
[ ! -e "$T/release-$tag" ] || { echo "release already exists" >&2; exit 1; }
printf '%s' "$desc" > "$T/release-$tag"
EOF
printf '#!/bin/sh\necho "$1" >> "$T/sleep.log"\n' > "$t/bin/sleep"
chmod +x "$t/bin/curl" "$t/bin/release-cli" "$t/bin/sleep"
printf '# Changelog\n\n## [Unreleased]\n\n## [0.1.0] - 2026-12-06\n\n### Added\n\n- one\n\n## [0.0.9] - 2026-11-01\n\n- old\n' > "$t/repo/CHANGELOG.md"
run() { (cd "$t/repo" && env T="$t" HOME="$t/fakehome" PATH="${P:-$t/bin:$PATH}" CI_COMMIT_TAG="$1" CI_JOB_TOKEN=job-token \
	CI_API_V4_URL=https://gitlab.example/api/v4 CI_PROJECT_ID=7 sh "$root/scripts/gitlab-release.sh"); }

! run v0.1.0 2> "$t/err" || fail "no signed build passed"
grep -qF "$t/fakehome/forge/releases/shed/v0.1.0/SHA256SUMS.sig did not appear within 30 min" "$t/err" || fail "the timeout names no path: $(cat "$t/err")"
[ "$(wc -l < "$t/sleep.log" | tr -d ' ')" = 60 ] && [ "$(sort -u "$t/sleep.log")" = 30 ] || fail "the wait is not 60 polls of 30 s"
[ ! -e "$t/curl.log" ] && [ ! -e "$t/release-cli.log" ] || fail "a timed-out job uploaded or released"

d="$t/fakehome/forge/releases/shed/v0.1.0"
mkdir -p "$d"
printf 'bin\000\001\377\r\n' > "$d/shed-aarch64-apple-darwin"
printf 'script' > "$d/shed-fake-link.py"
printf 'sums\n' > "$d/SHA256SUMS"
printf 'sig\n' > "$d/SHA256SUMS.sig"
run v0.1.0 > "$t/out" || fail "the release run failed"
api=https://gitlab.example/api/v4/projects/7
for f in SHA256SUMS SHA256SUMS.sig shed-aarch64-apple-darwin shed-fake-link.py; do
	cmp -s "$d/$f" "$t/registry/$f" || fail "$f was not uploaded byte for byte"
	grep -qxF "$api/packages/generic/shed/v0.1.0/$f" "$t/links-v0.1.0" || fail "no link for $f"
done
[ "$(ls "$t/registry" | wc -l | tr -d ' ')" = 4 ] || fail "uploaded files outside the folder"
[ "$(grep -c . "$t/links-v0.1.0")" = 4 ] || fail "not one link per file"
[ "$(grep -c 'JOB-TOKEN: job-token' "$t/curl.log")" = "$(grep -c . "$t/curl.log")" ] || fail "a curl call without CI_JOB_TOKEN"
[ "$(tr '\n' ' ' < "$t/link-fields")" = "name=SHA256SUMS link_type=other name=SHA256SUMS.sig link_type=other name=shed-aarch64-apple-darwin link_type=package name=shed-fake-link.py link_type=package " ] ||
	fail "wrong link types: $(cat "$t/link-fields")"
[ "$(cat "$t/release-v0.1.0")" = "$(printf '### Added\n\n- one')" ] || fail "the notes are not the CHANGELOG section: $(cat "$t/release-v0.1.0")"

run v0.1.0 > "$t/out" || fail "a rerun failed"
[ "$(grep -c '^create' "$t/release-cli.log")" = 1 ] || fail "a rerun created the release again"
[ "$(grep -c . "$t/links-v0.1.0")" = 4 ] || fail "a rerun duplicated links"
sed -i.bak '/SHA256SUMS.sig$/d' "$t/links-v0.1.0"
run v0.1.0 > "$t/out" || fail "a rerun with a missing link failed"
[ "$(grep -c . "$t/links-v0.1.0")" = 4 ] && grep -q 'SHA256SUMS.sig$' "$t/links-v0.1.0" || fail "a rerun did not add only the missing link"

mkdir -p "$t/fakehome/forge/releases/shed/v0.2.0"
printf 'sig\n' > "$t/fakehome/forge/releases/shed/v0.2.0/SHA256SUMS.sig"
run v0.2.0 > "$t/out" || fail "a tag with no CHANGELOG section failed"
[ "$(cat "$t/release-v0.2.0")" = "shed v0.2.0" ] || fail "the default notes are wrong: $(cat "$t/release-v0.2.0")"

mkdir "$t/nocli" && cp "$t/bin/curl" "$t/nocli/"
! P="$t/nocli:/usr/bin:/bin" run v0.1.0 2> "$t/err" || fail "a runner without release-cli passed"
grep -qF "release-cli is not installed" "$t/err" || fail "a missing release-cli is not named: $(cat "$t/err")"
echo "gitlab-release-test: ok"
