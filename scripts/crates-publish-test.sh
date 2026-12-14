#!/bin/sh
# crates-publish-test (#689): scripts/crates-publish.sh against a stub crates.io on 127.0.0.1 (a curl wrapper points
# crates.io's URL at it, then runs the real curl) whose token exchange answers 400 with a JSON error. It checks the job
# fails, prints the status and crates.io's error, never prints the JWT, and publishes nothing. #747: with shed-core already on
# crates.io and the exchange accepted, it prints shed-core's skip line and publishes the rest in one cargo publish.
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
    def do_POST(self):
        if b"accepted" in self.rfile.read(int(self.headers.get("Content-Length", 0))):
            self.answer(200, b'{"token":"cio-short-lived"}')
        else:
                self.answer(400, b'{"errors":[{"detail":"No matching Trusted Publishing config found"}]}')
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

jwt=eyJ.secret-id-token.sig
! env -u CARGO_REGISTRY_TOKEN T="$t" PORT="$port" PATH="$t/bin:$PATH" CRATES_IO_ID_TOKEN="$jwt" \
	sh "$root/scripts/crates-publish.sh" > "$t/out" 2>&1 || fail "a refused token exchange passed"
grep -qF 'HTTP 400' "$t/out" || fail "no HTTP status: $(cat "$t/out")"
grep -qF '"detail":"No matching Trusted Publishing config found"' "$t/out" || fail "no crates.io error: $(cat "$t/out")"
! grep -qF "$jwt" "$t/out" || fail "the JWT was printed"
[ ! -e "$t/published" ] || fail "it published after a refused exchange: $(cat "$t/published")"

env -u CARGO_REGISTRY_TOKEN T="$t" PORT="$port" PATH="$t/bin:$PATH" CRATES_IO_ID_TOKEN=accepted \
	sh "$root/scripts/crates-publish.sh" > "$t/out" 2>&1 || fail "an accepted publish failed: $(cat "$t/out")"
grep -qxF "shed-core 0.9.0 is on crates.io already: skipped" "$t/out" || fail "no skip line for shed-core: $(cat "$t/out")"
[ "$(wc -l < "$t/published")" -eq 1 ] || fail "not one cargo publish: $(cat "$t/published")"
call=$(cat "$t/published")
case $call in "cargo publish --locked -p "*" token=cio-short-lived") ;; *) fail "unexpected publish: $call" ;; esac
! printf '%s\n' "$call" | grep -qF -- "-p shed-core " || fail "shed-core was published: $call"
manifests=$(ls "$root"/crates/*/Cargo.toml | wc -l)
[ "$(printf '%s\n' "$call" | tr ' ' '\n' | grep -cxF -- -p)" -eq $((manifests - 1)) ] || fail "not one -p per other crate: $call"
for m in "$root"/crates/*/Cargo.toml; do
	c=$(awk -F'"' '/^name = /{print $2; exit}' "$m")
	[ "$c" = shed-core ] || printf '%s\n' "$call" | grep -qF -- "-p $c " || fail "$c not published: $call"
done
echo "crates-publish-test: ok"
