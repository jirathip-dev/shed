#!/bin/sh
# gitlab-release (#658, docs/releases/gitlab.md): the GitLab CI release job for a v tag. It waits up to 30 min for the
# forge's signed build in $HOME/forge/releases/shed/$CI_COMMIT_TAG (SHA256SUMS.sig comes last), uploads every file in it
# unchanged to the generic package registry, then makes the tag's release (notes: the version's CHANGELOG.md section)
# and links each file once. Only CI_JOB_TOKEN authenticates; a rerun on the same tag adds only what is missing.
set -eu
fail() { echo "gitlab-release: $*" >&2; exit 1; }
for t in curl release-cli; do
	command -v "$t" >/dev/null 2>&1 || fail "$t is not installed on this runner (docs/releases/gitlab.md)"
done
tag=${CI_COMMIT_TAG:?}
token=${CI_JOB_TOKEN:?}
d="$HOME/forge/releases/shed/$tag"
waited=0
until [ -f "$d/SHA256SUMS.sig" ]; do
	[ "$waited" -lt 1800 ] || fail "$d/SHA256SUMS.sig did not appear within 30 min"
	sleep 30
	waited=$((waited + 30))
done
base="${CI_API_V4_URL:?}/projects/${CI_PROJECT_ID:?}/packages/generic/shed/$tag"
files=$(cd "$d" && ls | LC_ALL=C sort)
for f in $files; do
	curl --fail -sS -H "JOB-TOKEN: $token" --upload-file "$d/$f" "$base/$f" >/dev/null
done
api="$CI_API_V4_URL/projects/$CI_PROJECT_ID"
have=$(curl -sS -H "JOB-TOKEN: $token" -w '\n%{http_code}' "$api/releases/$tag")
code=$(printf '%s\n' "$have" | tail -n 1)
case "$code" in
200) ;;
404) have= ;;
*) fail "reading the $tag release answered HTTP $code" ;;
esac
if [ "$code" = 404 ]; then
	v=${tag#v}
	notes=$(awk -v h="## [$v]" 'index($0, h) == 1 { on = 1; next } on && /^## \[/ { exit } on' CHANGELOG.md 2>/dev/null |
		sed -e '/./,$!d')
	[ -n "$notes" ] || notes="shed $tag"
	release-cli create --tag-name "$tag" --name "shed $tag" --description "$notes"
fi
for f in $files; do
	case "$have" in *"$base/$f\""*) continue ;; esac
	case "$f" in SHA256SUMS | SHA256SUMS.sig) type=other ;; *) type=package ;; esac
	curl --fail -sS -H "JOB-TOKEN: $token" --data-urlencode "name=$f" --data-urlencode "url=$base/$f" \
		--data-urlencode "link_type=$type" "$api/releases/$tag/assets/links" >/dev/null
done
echo "gitlab-release: $tag released with $(echo "$files" | wc -l | tr -d ' ') files"
