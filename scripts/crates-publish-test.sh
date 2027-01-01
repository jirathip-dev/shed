#!/bin/sh
# crates-publish-test (#689, #757): scripts/crates-publish.sh against a stub crates.io on 127.0.0.1 (a curl wrapper points
# crates.io's URL at it, then runs the real curl). With no CARGO_REGISTRY_TOKEN it fails naming crates-io-auth-action and
# publishes nothing. #747: with shed-core already on crates.io and a token, it prints shed-core's skip line and publishes
# the rest in one cargo publish with that token.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
pid=
trap '[ -z "$pid" ] || { kill "$pid"; wait "$pid" || true; } 2>/dev/null; rm -rf "$t"' EXIT
fail() { echo "crates-publish-test: $*" >&2; exit 1; }
mkdir -p "$t/bin"
cat > "$t/server.py" <<'PY'
import http.server, sys
class H(http.server.BaseHTTPRequestHandler):
    def answer(self, code, body):
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_GET(self):
        if self.path.startswith("/api/v1/crates/shed-core/"):
            self.answer(200, b'{"version":{}}')
        else:
            self.answer(404, b'{"errors":[{"detail":"Not Found"}]}')
    def log_message(self, *a):
        pass
s = http.server.HTTPServer(("127.0.0.1", 0), H)
with open(sys.argv[1], "w") as f:
    f.write(f"{s.server_address[1]}\n")
s.serve_forever()
PY
real_curl=$(command -v curl)
cat > "$t/bin/curl" <<SH
#!/bin/sh
for a; do shift; set -- "\$@" "\$(printf '%s' "\$a" | sed "s|^https://crates.io/|http://127.0.0.1:\$PORT/|")"; done
exec "$real_curl" "\$@"
SH
printf '#!/bin/sh\n[ "$1" = pkgid ] || { echo "cargo $* token=$CARGO_REGISTRY_TOKEN" >> "$T/published"; exit 0; }\necho "path+file:///x#$4@0.9.0"\n' > "$t/bin/cargo"
chmod +x "$t/bin/curl" "$t/bin/cargo"
mkfifo "$t/port"
python3 "$t/server.py" "$t/port" &
pid=$!
read -r port < "$t/port"

! env -u CARGO_REGISTRY_TOKEN T="$t" PORT="$port" PATH="$t/bin:$PATH" \
	sh "$root/scripts/crates-publish.sh" > "$t/out" 2>&1 || fail "a publish with no token passed"
grep -qF 'crates-io-auth-action' "$t/out" || fail "no hint at the auth action: $(cat "$t/out")"
[ ! -e "$t/published" ] || fail "it published with no token: $(cat "$t/published")"

env T="$t" PORT="$port" PATH="$t/bin:$PATH" CARGO_REGISTRY_TOKEN=cio-short-lived \
	sh "$root/scripts/crates-publish.sh" > "$t/out" 2>&1 || fail "an accepted publish failed: $(cat "$t/out")"
grep -qxF "shed-core 0.9.0 is on crates.io already: skipped" "$t/out" || fail "no skip line for shed-core: $(cat "$t/out")"
[ "$(wc -l < "$t/published")" -eq 1 ] || fail "not one cargo publish: $(cat "$t/published")"
call=$(cat "$t/published")
case $call in "cargo publish --locked -p "*" token=cio-short-lived") ;; *) fail "unexpected publish: $call" ;; esac
! printf '%s\n' "$call" | grep -qF -- "-p shed-core " || fail "shed-core was published: $call"
manifests=$(grep -L '^publish = false' "$root"/crates/*/Cargo.toml)
[ "$(printf '%s\n' "$call" | tr ' ' '\n' | grep -cxF -- -p)" -eq $(($(echo "$manifests" | wc -l) - 1)) ] || fail "not one -p per other crate: $call"
for m in $manifests; do
	c=$(awk -F'"' '/^name = /{print $2; exit}' "$m")
	[ "$c" = shed-core ] || printf '%s\n' "$call" | grep -qF -- "-p $c " || fail "$c not published: $call"
done
! printf '%s\n' "$call" | grep -qF -- "-p shed-gen " || fail "shed-gen, which is never published, was: $call"
echo "crates-publish-test: ok"
