# An offline test of the module: what it does before any image is pulled. No network, so the images
# cannot be pulled and the app does not start; that part is the manual test in README.md.
#
# It checks: the node RPC password and the app's password are made at first start, outside the Nix
# store; .env is 0600 and holds them; the rpcauth line is the HMAC of that password (as Knots'
# rpcauth.py makes it); without the image's setup page the browser page (web) is off; every app port is on loopback in the settings; the start fails at the pull, and
# says so, rather than starting half the app.
#
#   nix-build -E 'with import <nixpkgs> {}; import ./nix/stream/test.nix { inherit pkgs; module = ./nix/stream/module.nix; }'
{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "lightning-stream-module";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.python3 ];
    # a stand-in for the Lightning node's certificate (no Lightning node here)
    systemd.tmpfiles.rules = [ "f /var/lib/test-ln/tls.cert 0644 root root - not-a-real-cert" ];
    services.lightning-stream = {
      enable = true;
      node.bitcoindInstance = null;
      lightning.tlsCert = "/var/lib/test-ln/tls.cert";
      lightning.adminMacaroon = "/var/lib/test-ln/admin.macaroon";
      lightning.unit = null;
    };
  };
  testScript = ''
    machine.wait_for_unit("docker.service")
    machine.wait_for_unit("lightning-stream-rpcauth.service")
    machine.wait_for_unit("lightning-stream-ui-password.service")
    # no setup page (services.node-wizard) here: no browser page, no port opened
    machine.fail("systemctl cat lightning-stream-web.service")
    d = "/var/lib/lightning-stream"
    machine.wait_until_succeeds(f"test -s {d}/.env", timeout=120)
    machine.succeed(f"test \"$(stat -c %a {d}/.env)\" = 600")
    machine.succeed(f"test \"$(stat -c %a {d}/secrets)\" = 700")
    machine.succeed(f"test \"$(stat -c %a {d}/node-rpcauth.conf)\" = 640")

    ui = machine.succeed(f"cat {d}/secrets/ui-password").strip()
    rpc = machine.succeed(f"cat {d}/secrets/node-rpc-password").strip()
    assert len(ui) >= 20 and len(rpc) >= 20
    machine.succeed(f"grep -qx 'LS_UI_PASSWORD={ui}' {d}/.env")
    machine.succeed(f"grep -qx 'LS_NODE_RPC_PASS={rpc}' {d}/.env")
    machine.succeed(f"grep -qx 'LS_NODE_RPC_USER=lightning-stream' {d}/.env")
    machine.succeed(f"grep -qx 'LS_HASHMAKER=0' {d}/.env")
    machine.succeed(f"grep -qx 'LS_DATUM=127.0.0.1:23339' {d}/.env")
    machine.succeed(f"grep -qx 'COMPOSE_PROFILES=' {d}/.env")

    # the rpcauth line, checked as the node checks it
    machine.succeed(
      "python3 - <<'EOF'\n"
      "import hmac\n"
      f"pw = open('{d}/secrets/node-rpc-password').read().strip()\n"
      f"line = open('{d}/node-rpcauth.conf').read().strip()\n"
      "user, rest = line[len('rpcauth='):].split(':')\n"
      "salt, h = rest.split('$')\n"
      "assert user == 'lightning-stream'\n"
      "assert hmac.new(salt.encode(), pw.encode(), 'sha256').hexdigest() == h\n"
      "EOF"
    )

    # no secret in the store
    machine.fail(f"grep -rlF '{ui}' /nix/store/*lightning-stream* 2>/dev/null")
    machine.fail(f"grep -rlF '{rpc}' /nix/store/*lightning-stream* 2>/dev/null")

    # no network: the pull fails, the unit says so and retries; no container runs
    machine.wait_until_succeeds("journalctl -u lightning-stream | grep -Eqi 'pull|git.lazarus-xbt.xyz|dial|lookup'", timeout=300)
    machine.fail("systemctl is-active lightning-stream")
    machine.succeed("test -z \"$(docker ps -q)\"")

    # no admin macaroon: the node-keys step is skipped, not failed
    machine.fail("systemctl is-failed lightning-stream-node-keys")
  '';
}
