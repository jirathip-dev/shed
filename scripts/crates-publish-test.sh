#!/bin/sh
# crates-publish-test (#689): scripts/crates-publish.sh against a stub crates.io on 127.0.0.1 (a curl wrapper points
# crates.io's URL at it, then runs the real curl) whose token exchange answers 400 with a JSON error. It checks the job
# fails, prints the status and crates.io's error, never prints the JWT, and publishes nothing.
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
        self.answer(404, b'{"errors":[{"detail":"Not Found"}]}')
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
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
printf '#!/bin/sh\n[ "$1" = pkgid ] || { echo "cargo $*" >> "$T/published"; exit 1; }\necho "path+file:///x#$4@0.9.0"\n' > "$t/bin/cargo"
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
echo "crates-publish-test: ok"
