#!/usr/bin/env bash
# A quick check of the browser page's gate (lightning-stream-web), without a VM: the module's own nginx
# config, run as a normal user on high ports, between a stand-in setup page (HTTPS, a session "good" is
# valid) and a stand-in app (echoes what reaches it). Needs nix, python3, openssl, curl.
#
#   nix/stream/web-check.sh /path/to/datum-node-image-checkout
#
# It checks: no or a bad setup-page session gets the "log in first" page (401) and never the app; a
# valid one reaches the app with the app's cookie only (not the setup page's), Host kept and
# X-Forwarded-Proto https; GET /login goes to the start page, which shows the app's password; the
# seed page shows the words; the internal files cannot be fetched; a bad Host is refused; plain http on
# the port is sent to https; the setup page is asked once per session for many requests (the 30 s cache).
set -euo pipefail
dni=${1:?the path of a datum-node-image checkout (the flake the module is evaluated in)}
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$T"' EXIT
mkdir -p "$T/cred" "$T/run"

cat > "$T/eval.nix" <<EOF
let
  dni = builtins.getFlake "$dni";
  c = (dni.nixosConfigurations.blake2b-vps-image.extendModules {
    modules = [ $here/module.nix { services.lightning-stream.enable = true; } ];
  }).config;
  pkgs = dni.inputs.nixpkgs.legacyPackages.x86_64-linux;
  s = c.systemd.services.lightning-stream-web.serviceConfig.ExecStart;
in pkgs.writeText "web-start" s
EOF
start=$(cat "$(nix build --impure --no-link --print-out-paths --cores 2 --max-jobs 1 -f "$T/eval.nix")")
nginx=${start%% *}
conf=$(grep -o '/nix/store/[^ ]*-lightning-stream-web.conf' <<<"$start")
proxy=$(grep -o '/nix/store/[^ ;]*-lightning-stream-web-proxy.conf' "$conf" | head -1)

openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout "$T/cred/tls.key" \
  -out "$T/cred/tls.crt" -days 1 -subj /CN=blake2b-node -addext subjectAltName=DNS:blake2b-node 2>/dev/null
echo 'TestPassw0rd-abc' > "$T/cred/ui-password"
echo 'abandon ability able about above absent absorb abstract absurd abuse access accident account accuse achieve acid acoustic acquire across act action actor actress actual' > "$T/run/seed.txt"
sed -e "s|127.0.0.1:8482|127.0.0.1:18482|" -e "s|/run/lightning-stream-web|$T/run|g" "$proxy" > "$T/proxy.conf"
: > "$T/run/proxy-login.conf"
sed -e "s|/run/credentials/lightning-stream-web.service|$T/cred|g" -e "s|/run/lightning-stream-web|$T/run|g" \
  -e "s|listen 8443|listen 18443|" -e "s|listen \[::\]:8443|listen [::]:18443|" \
  -e "s|127.0.0.1:443/|127.0.0.1:18444/|" -e "s|$proxy|$T/proxy.conf|g" "$conf" > "$T/nginx.conf"

cat > "$T/wiz.py" <<'PY'
import http.server, ssl, sys
log = sys.argv[1]
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        open(log, 'a').write(self.path + ' ' + str(self.headers.get('Cookie')) + '\n')
        if self.path == '/api/update-status' and self.headers.get('Cookie') == 'session=good':
            self.send_response(200); self.send_header('Cache-Control', 'no-store'); self.end_headers(); self.wfile.write(b'{}')
        else:
            self.send_response(302); self.send_header('Location', '/login'); self.end_headers()
    def log_message(self, *a): pass
s = http.server.HTTPServer(('127.0.0.1', 18444), H)
c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain(sys.argv[2], sys.argv[3])
s.socket = c.wrap_socket(s.socket, server_side=True); s.serve_forever()
PY
cat > "$T/app.py" <<'PY'
import http.server
class H(http.server.BaseHTTPRequestHandler):
    def r(self):
        self.rfile.read(int(self.headers.get('Content-Length') or 0))
        b = ('APP %s %s host=%s cookie=%s proto=%s\n' % (self.command, self.path, self.headers.get('Host'),
             self.headers.get('Cookie'), self.headers.get('X-Forwarded-Proto'))).encode()
        self.send_response(200); self.send_header('Content-Length', str(len(b))); self.end_headers(); self.wfile.write(b)
    do_GET = r; do_POST = r
    def log_message(self, *a): pass
http.server.HTTPServer(('127.0.0.1', 18482), H).serve_forever()
PY
python3 -I "$T/wiz.py" "$T/wiz.log" "$T/cred/tls.crt" "$T/cred/tls.key" &
python3 -I "$T/app.py" &
"$nginx" -e stderr -p "$T/run" -c "$T/nginx.conf" 2> "$T/nginx.err" &
sleep 1

u=https://127.0.0.1:18443
fails=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fails=$((fails + 1)); }
code() { curl -sk -o "$T/body" -w '%{http_code} %{redirect_url}' "$@"; }
expect() { local what=$1 want=$2; shift 2; local got; got=$(code "$@"); [[ $got == "$want"* ]] && ok "$what" || bad "$what: $got"; }

expect "no session: log in first" 401 $u/
grep -q 'Log in to your box first' "$T/body" && ! grep -q APP "$T/body" && ok "  and the app is not reached" || bad "  the app was reached"
expect "bad session: log in first" 401 -H 'Cookie: session=bad' $u/
expect "valid session: the app" 200 -H 'Cookie: session=good; csrf=x; lang=en; xbtui=SID' $u/a?b=1
grep -qx 'APP GET /a?b=1 host=127.0.0.1:18443 cookie=xbtui=SID proto=https' "$T/body" && ok "  the app's cookie only, Host kept, https" || bad "  got: $(cat "$T/body")"
expect "POST reaches the app" 200 -X POST -d a=b -H 'Cookie: session=good; xbtui=S' $u/buy
head -c 2097152 /dev/zero > "$T/piece"
expect "a 2 MiB piece of a file reaches the app" 200 -X POST --data-binary "@$T/piece" -H 'Content-Type: application/octet-stream' -H 'Cookie: session=good; xbtui=S' "$u/files-upload?name=a.bin&offset=0"
expect "GET /login: the start page" "302 $u/_box/start" -H 'Cookie: session=good' $u/login
expect "POST /login: the app" 200 -X POST -d password=x -H 'Cookie: session=good' $u/login
expect "start page" 200 -H 'Cookie: session=good' $u/_box/start
grep -q 'TestPassw0rd-abc' "$T/body" && ok "  shows the app's password" || bad "  no password"
expect "seed page" 200 -H 'Cookie: session=good' $u/_box/seed
grep -q 'abandon ability' "$T/body" && ok "  shows the words" || bad "  no words"
expect "seed page, no session" 401 $u/_box/seed
expect "password file not fetchable" 404 -H 'Cookie: session=good' $u/_box/raw/password
expect "seed file not fetchable" 404 -H 'Cookie: session=good' $u/_box/raw/seed
expect "bad Host refused" 400 -H 'Host: <x>' -H 'Cookie: session=good' $u/
expect "http:// sent to https://" "301 $u/foo" http://127.0.0.1:18443/foo
for _ in 1 2 3 4 5; do code -H 'Cookie: session=good' $u/x > /dev/null; done
n=$(grep -c 'session=good' "$T/wiz.log")
[ "$n" = 1 ] && ok "the setup page asked once for a session's many requests" || bad "setup page asked $n times"

if [ "$fails" = 0 ]; then echo "all passed"; else echo "$fails failed"; cat "$T/nginx.err"; exit 1; fi
