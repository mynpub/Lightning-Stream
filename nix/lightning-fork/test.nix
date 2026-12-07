# One machine: a pruned regtest Bitcoin Knots node with BLAKE2b from block 150 (the image's
# Knots build), and Lightning Fork on it through the module. Nobody types anything.
#
# It checks that the RPC login is made at first boot and accepted by Knots through
# includeconf, that the wallet is created and unlocked on its own, that the BLAKE2b
# activation-header check passes, that `lncli getinfo` answers, that a restart unlocks the
# wallet again from the password file, and that no secret is in the Nix store.
{
  pkgs,
  module,
  knots,
}:
let
  activation = 150;
in
pkgs.testers.runNixOSTest {
  name = "lightning-fork-module";

  nodes.machine =
    { config, ... }:
    {
      imports = [ module ];
      virtualisation.memorySize = 2048;
      virtualisation.cores = 2;
      environment.systemPackages = [
        knots
        pkgs.jq
      ];

      services.bitcoind.regtest = {
        enable = true;
        package = knots;
        prune = 550;
        extraConfig = ''
          regtest=1
          server=1
          includeconf=${config.services.lightning-fork.bitcoind.rpcAuth.confFile}
          [regtest]
          testactivationheight=blake2b@${toString activation}
          rpcbind=127.0.0.1
          rpcallowip=127.0.0.1
          zmqpubrawblock=tcp://127.0.0.1:28332
          zmqpubrawtx=tcp://127.0.0.1:28333
        '';
      };

      services.lightning-fork = {
        enable = true;
        network = "regtest";
        blake2bActivationHeight = activation;
        openFirewall = true;
        alias = "nixos-test";
        bitcoind.rpcHost = "127.0.0.1:18443";
        bitcoind.rpcAuth.bitcoindService = "bitcoind-regtest";
      };
    };

  testScript = ''
    import json

    cli = "runuser -u bitcoind-regtest -- bitcoin-cli -regtest -datadir=/var/lib/bitcoind-regtest"
    secrets = "/var/lib/lightning-fork-secrets"
    lnd = "/var/lib/lightning-fork"

    machine.wait_for_unit("lightning-fork-secrets.service")
    machine.wait_for_unit("bitcoind-regtest.service")
    machine.wait_for_unit("lightning-fork.service")

    with subtest("Knots takes the generated rpcauth login"):
        machine.succeed(f"grep -q '^rpcauth=lightning-fork:[0-9a-f]\\{{32\\}}\\$[0-9a-f]\\{{64\\}}$' {secrets}/bitcoind-rpcauth.conf")
        pw = machine.succeed(f"cat {secrets}/rpc-password").strip()
        machine.fail(f"grep -qF '{pw}' {secrets}/bitcoind-rpcauth.conf")
        machine.wait_until_succeeds(
            f"curl -fsS --user lightning-fork:$(cat {secrets}/rpc-password) "
            "--data-binary '{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"getblockcount\",\"params\":[]}' "
            "http://127.0.0.1:18443/",
            timeout=120,
        )
        machine.fail(
            "curl -fsS --user lightning-fork:wrong "
            "--data-binary '{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"getblockcount\",\"params\":[]}' "
            "http://127.0.0.1:18443/"
        )
        # the cookie still works beside rpcauth
        machine.succeed(f"{cli} getblockcount")

    with subtest("the wallet is created and unlocked without interaction"):
        machine.wait_for_unit("lightning-fork-wallet-init.service", timeout=600)
        machine.succeed(f"test \"$(wc -w < {secrets}/seed.txt)\" = 24")
        machine.succeed(f"test \"$(stat -c '%a %U' {secrets}/seed.txt)\" = '400 root'")
        machine.succeed(f"test \"$(stat -c '%a %U' {secrets}/wallet-password)\" = '600 root'")
        machine.succeed(f"test \"$(stat -c '%a %U' {secrets}/rpc-password)\" = '600 root'")
        machine.succeed(f"test -s {lnd}/data/chain/bitcoin/regtest/wallet.db")
        machine.succeed(f"test -s {lnd}/data/chain/bitcoin/regtest/admin.macaroon")

    with subtest("mine past the BLAKE2b activation height"):
        machine.succeed(f"{cli} createwallet miner >&2")
        addr = machine.succeed(f"{cli} -rpcwallet=miner getnewaddress").strip()
        machine.succeed(f"{cli} generatetoaddress 210 {addr} >&2")
        hdr = machine.succeed(f"{cli} getblockheader $({cli} getblockhash ${toString activation}) false").strip()
        assert len(hdr) == 328, f"activation header is {len(hdr) // 2} bytes, not 164"

    with subtest("lncli getinfo answers"):
        machine.wait_until_succeeds("lncli getinfo", timeout=300)
        machine.wait_until_succeeds("lncli getinfo | jq -e '.block_height >= 210'", timeout=300)
        info = json.loads(machine.succeed("lncli getinfo"))
        print(info)
        assert "blake2b" in info["version"], info["version"]
        assert info["alias"] == "nixos-test"
        ident = json.loads(machine.succeed(f"cat {lnd}/data/chain/bitcoin/regtest/chain-identity.json"))
        print(ident)
        assert ident["state"] == "confirmed", ident

    with subtest("REST and gRPC are on localhost only, the peer port is open"):
        machine.succeed("ss -ltn | grep -q '127.0.0.1:8080 '")
        machine.succeed("ss -ltn | grep -q '127.0.0.1:10009 '")
        machine.fail("ss -ltn | grep -q '0.0.0.0:8080 '")
        print(machine.succeed("ss -ltn"))
        machine.succeed("ss -ltn | grep -Eq '(0.0.0.0|\\*):9735 '")

    with subtest("tls.cert is world-readable, the rest is not"):
        machine.succeed(f"test \"$(stat -c %a {lnd}/tls.cert)\" = 644")
        machine.succeed(f"runuser -u nobody -- cat {lnd}/tls.cert > /dev/null")
        machine.fail(f"runuser -u nobody -- cat {lnd}/tls.key")
        machine.fail(f"runuser -u nobody -- ls {lnd}/data")
        machine.fail(f"runuser -u nobody -- cat {secrets}/wallet-password")
        machine.fail(f"runuser -u nobody -- cat {secrets}/seed.txt")
        machine.succeed(f"runuser -u nobody -- cat {secrets}/bitcoind-rpcauth.conf")

    with subtest("no secret is in the Nix store"):
        for f in ["wallet-password", "rpc-password"]:
            s = machine.succeed(f"cat {secrets}/{f}").strip()
            assert len(s) >= 32
            machine.fail(f"nix-store -qR /run/current-system | xargs grep -rlF -- '{s}'")
        word = machine.succeed(f"cut -d' ' -f1-3 {secrets}/seed.txt").strip()
        machine.fail(f"grep -rlF -- '{word}' /etc /nix/store/*lnd.conf")

    with subtest("a restart unlocks the wallet from the password file"):
        seed = machine.succeed(f"cat {secrets}/seed.txt")
        machine.succeed("systemctl restart lightning-fork.service")
        machine.wait_until_succeeds("lncli getinfo | jq -e '.block_height >= 210'", timeout=300)
        machine.succeed("systemctl restart lightning-fork-wallet-init.service")
        machine.succeed("journalctl -u lightning-fork-wallet-init.service | grep -q 'wallet exists'")
        assert machine.succeed(f"cat {secrets}/seed.txt") == seed
        machine.succeed("lncli newaddress p2tr | jq -e '.address | startswith(\"bcrt1p\")'")
  '';
}
