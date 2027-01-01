#!/bin/sh
# protocol-test (#1018): pr-linux.yml's own protocol steps on branches that each raised PROTOCOL from 12 to 14 after
# their common ancestor, whose older protocol hides a dropped method. A promotion is compared with main as it stands, a
# pull request to staging as merged: each must fail on a dropped method and pass with none or an added one. A promotion
# that drops one passes only with a protocol above main's. A revision git can't read fails both, and a target without
# the document passes only when the pull request merges into it.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "${t:?}"' EXIT
fail() { echo "protocol-test: $*" >&2; exit 1; }
workflow=$root/.github/workflows/pr-linux.yml
step() {
  awk -v name="      - name: $2" '/^      - /{on = $0 == name} on' "$workflow" > "$t/step"
  grep -qx "        if: github.base_ref == '$1'" "$t/step" || fail "no step '$2' for $1 in $workflow"
  grep -qxF '          BASE_SHA: ${{ github.event.pull_request.base.sha }}' "$t/step" || fail "the $1 step does not take the target's own revision"
  sed -n 's/^        run: //p' "$t/step" > "$t/$1.sh"
  [ -s "$t/$1.sh" ] || fail "the $1 step runs nothing"
}
step main "Check the protocol against the promotion target"
step staging "Check the merged protocol against staging"

g() { git -C "$t/repo" -c user.name=t -c user.email=t@example.invalid "$@"; }
schema() {
  protocol=$1
  shift
  {
    printf '{"info": {"x-protocol": %s}, "methods": [\n' "$protocol"
    for method in first "$@" last; do
      printf '{"name": "%s",\n' "$method"
      for line in 1 2 3 4 5 6; do printf '"x-%s": "%s",\n' "$line" "$method"; done
      [ "$method" = last ] && echo '"x-7": ""}]}' || echo '"x-7": ""},'
    done
  } > "$t/repo/docs/shed.openrpc.json"
  g add . && g commit -q --allow-empty -m "$(g branch --show-current): protocol $protocol: $*"
}
against() { (cd "$t/repo" && BASE_SHA=$2 sh -eu "$t/$1.sh") > "$t/log" 2>&1; }
passes() { against "$1" "$2" || { cat "$t/log" >&2; fail "$3"; }; }
drops() {
  if against "$1" "$2"; then cat "$t/log" >&2; fail "$4 passed"; fi
  grep -qx "  method $3: gone" "$t/log" || { cat "$t/log" >&2; fail "$4 failed, but not on the dropped method"; }
}
refuses() {
  if against "$1" "$2"; then cat "$t/log" >&2; fail "$4 passed"; fi
  grep -q "^protocol: $3" "$t/log" || { cat "$t/log" >&2; fail "$4 failed, but not with '$3'"; }
}
diverged() {
  ancestor=$(g merge-base "$1" HEAD)
  [ "$ancestor" != "$1" ] && [ "$ancestor" != "$(g rev-parse HEAD)" ] || fail "the branches did not diverge"
}
git init -q -b main "$t/repo"
mkdir "$t/repo/docs" "$t/repo/scripts"
cp "$root/scripts/protocol.py" "$t/repo/scripts/"
schema 12 hello ls get
root_commit=$(g rev-parse HEAD)

schema 14 hello ls get
main=$(g rev-parse HEAD)
g checkout -q -b promoted "$root_commit"
schema 14 hello ls get
diverged "$main"
passes main "$main" "an unchanged promotion failed"
schema 14 hello ls get kill
passes main "$main" "a promotion that adds a method failed"
schema 14 ls get kill
passes main "$ancestor" "the ancestor no longer hides the dropped method: this test proves nothing"
drops main "$main" hello "a promotion that drops a method of main's protocol"
g checkout -q -b lower "$root_commit"
schema 13 ls get
diverged "$main"
passes main "$ancestor" "the ancestor no longer hides the lower protocol: this test proves nothing"
drops main "$main" hello "a promotion that drops a method and lowers main's protocol"
schema 15 ls get
passes main "$main" "a promotion that drops a method and raises main's protocol failed"

g checkout -q -b staging "$root_commit"
schema 14 ls get
staging=$(g rev-parse HEAD)
g checkout -q -b feature "$root_commit"
schema 14 hello ls get
diverged "$staging"
passes staging "$staging" "a pull request behind staging failed on the method staging dropped"
schema 14 hello ls get kill
passes staging "$staging" "a pull request that adds a method failed"
schema 14 hello ls
passes main "$ancestor" "the ancestor no longer hides the dropped method: this test proves nothing"
drops staging "$staging" get "a pull request that drops a method of staging's protocol"
g checkout -q -b added "$root_commit"
schema 12 hello ls get kill
added=$(g rev-parse HEAD)
g checkout -q -b behind "$root_commit"
g commit -q --allow-empty -m "behind"
diverged "$added"
passes staging "$added" "a pull request behind a method staging gained failed"
schema 13 hello ls get
refuses staging "$staging" "HEAD does not merge into " "a pull request that conflicts with staging"

for target in main staging; do
  refuses "$target" no-such-revision "git .* failed:" "a $target revision that does not exist"
  refuses "$target" "" "git .* failed:" "an empty $target revision"
done
if (cd "$t/repo" && scripts/protocol.py --merged) > "$t/log" 2>&1; then fail "--merged without a revision passed"; fi
g checkout -q -b bare "$root_commit"
g rm -q docs/shed.openrpc.json
echo bare > "$t/repo/other"
g add . && g commit -q -m "bare: no document"
bare=$(g rev-parse HEAD)
g checkout -q -b onto-bare "$root_commit"
g commit -q --allow-empty -m "onto-bare"
diverged "$bare"
passes staging "$bare" "a pull request that merges into a staging without the document failed"
grep -q "nothing to compare$" "$t/log" || { cat "$t/log" >&2; fail "the missing document is not reported"; }
echo onto-bare > "$t/repo/other"
g add . && g commit -q -m "onto-bare: conflict"
refuses staging "$bare" "HEAD does not merge into " "a pull request that conflicts with a staging without the document"
g checkout -q -b undocumented "$root_commit"
g rm -q docs/shed.openrpc.json
g commit -q -m "undocumented: no document"
refuses staging "$root_commit" ".* the merge drops it$" "a pull request that deletes the document"
echo "protocol-test: ok"
