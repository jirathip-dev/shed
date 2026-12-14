#!/bin/sh
# package-test (#751): runs the package gate's own `run` on a workspace of shed-fixture and the shed-dep it depends on,
# under a stand-in shared CARGO_HOME. Two runs started together must both pass and leave a shed-* folder in that home's
# registry/src alone, and the gate must fail once shed-dep reads a file outside its folder.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "${t:?}"' EXIT
fail() { echo "package-test: $*" >&2; exit 1; }
python3 -I -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["run"])' "$root/.gatekeeper/gates/package.toml" > "$t/run.sh"
home=$t/cargo-home
stale=$home/registry/src/somewhere/shed-other-0.1.0
mkdir -p "$stale"
for c in "${CARGO_HOME:-$HOME/.cargo}"/config.toml "${CARGO_HOME:-$HOME/.cargo}"/config; do
  [ ! -f "$c" ] || cp "$c" "$home/"
done
workspace() {
  w=$t/$1
  mkdir -p "$w/crates/shed-dep/src" "$w/crates/shed-fixture/src"
  printf '[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n' > "$w/Cargo.toml"
  printf 'version = 4\n\n[[package]]\nname = "shed-dep"\nversion = "0.1.0"\n\n[[package]]\nname = "shed-fixture"\nversion = "0.1.0"\ndependencies = ["shed-dep"]\n' > "$w/Cargo.lock"
  meta='version = "0.1.0"\nedition = "2024"\nlicense = "MIT"\ndescription = "x"\n'
  printf "[package]\nname = \"shed-dep\"\n$meta" > "$w/crates/shed-dep/Cargo.toml"
  printf "[package]\nname = \"shed-fixture\"\n$meta\n[dependencies]\nshed-dep = { path = \"../shed-dep\", version = \"0.1.0\" }\n" > "$w/crates/shed-fixture/Cargo.toml"
  printf '%s\n' "$2" > "$w/crates/shed-dep/src/lib.rs"
  echo 'pub const Y: &str = shed_dep::X;' > "$w/crates/shed-fixture/src/lib.rs"
  echo '"x"' > "$w/outside.txt"
}
gate() { (cd "$t/$1" && CARGO_HOME=$home CARGO_TARGET_DIR=$t/$1/target sh "$t/run.sh") > "$t/$1$2.log" 2>&1; }
workspace inside 'pub const X: &str = "x";'
workspace outside 'pub const X: &str = include!("../../../outside.txt");'
gate inside 1 &
first=$!
gate inside 2 || { cat "$t/inside2.log" >&2; fail "the second of two parallel runs failed on crates built from their own folders"; }
wait "$first" || { cat "$t/inside1.log" >&2; fail "the first of two parallel runs failed on crates built from their own folders"; }
[ -d "$stale" ] || fail "the gate deleted $stale from the shared cargo registry"
! gate outside "" || { cat "$t/outside.log" >&2; fail "a crate that reads a file outside its folder passed the gate"; }
grep -q 'outside.txt' "$t/outside.log" || { cat "$t/outside.log" >&2; fail "the outside crate failed, but not on the file outside its folder"; }
[ -d "$stale" ] || fail "the gate deleted $stale from the shared cargo registry"
echo "package gate: two parallel runs passed, shared registry kept, outside crate refused"
