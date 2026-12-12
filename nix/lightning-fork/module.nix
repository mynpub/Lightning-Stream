# NixOS module for Lightning Fork (lnd for XBT, Bitcoin with BLAKE2b proof of work).
#
# It runs lnd beside a Bitcoin Knots node that has followed the BLAKE2b chain (Knots
# v29.4.1 or later). Off by default.
#
# Secrets are made on the box at first boot, in /var/lib/lightning-fork-secrets, and never
# enter the Nix store:
#   rpc-password            the RPC password lnd logs in to the Knots node with
#   bitcoind-rpcauth.conf   an `rpcauth=` line (salted hash, no password) for the Knots node;
#                           add `includeconf=<this file>` to its bitcoin.conf
#   wallet-password         unlocks the wallet at every start (root only)
#   seed.txt                the wallet's 24-word seed (root only): back it up, then keep or
#                           delete it
#
# The wallet is created without any interaction on the first start, and unlocked on every
# start after.
#
# lnd's REST (127.0.0.1:8080) and gRPC (127.0.0.1:10009) listen on localhost only.
# tls.cert in the data directory is world-readable; the macaroons are not
# (data/chain/bitcoin/<network>/admin.macaroon, readable by root and the service user).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.lightning-fork;
  secrets = cfg.secretsDir;
  network = cfg.network;
  restUrl = "https://${cfg.rest.address}:${toString cfg.rest.port}";
  tlsCert = "${cfg.dataDir}/tls.cert";

  lndConf = pkgs.writeText "lnd.conf" ''
    [Application Options]
    listen=${cfg.p2p.address}:${toString cfg.p2p.port}
    rpclisten=${cfg.rpc.address}:${toString cfg.rpc.port}
    restlisten=${cfg.rest.address}:${toString cfg.rest.port}
    ${lib.optionalString (cfg.alias != null) "alias=${cfg.alias}"}
    ${lib.concatMapStrings (ip: "externalip=${ip}\n") cfg.externalIPs}

    [Bitcoin]
    bitcoin.${network}=true
    bitcoin.node=bitcoind
    ${lib.optionalString (
      cfg.blake2bActivationHeight != null
    ) "bitcoin.blake2b-activation-height=${toString cfg.blake2bActivationHeight}"}

    [Bitcoind]
    bitcoind.rpchost=${cfg.bitcoind.rpcHost}
    ${
      if cfg.bitcoind.rpcPolling then
        "bitcoind.rpcpolling=true"
      else
        ''
          bitcoind.zmqpubrawblock=${cfg.bitcoind.zmqBlock}
          bitcoind.zmqpubrawtx=${cfg.bitcoind.zmqTx}
        ''
    }

    ${cfg.extraConfig}
  '';

  # lncli for root, pointed at this node.
  lncli = pkgs.writeShellScriptBin "lncli" ''
    exec ${cfg.package}/bin/lncli \
      --lnddir=${cfg.dataDir} \
      --rpcserver=${cfg.rpc.address}:${toString cfg.rpc.port} \
      --network=${network} "$@"
  '';

  # Made once, at first boot. Kept on later boots.
  makeSecrets = pkgs.writeShellScript "lightning-fork-secrets" ''
    set -eu
    umask 077
    PATH=${
      lib.makeBinPath [
        pkgs.coreutils
        pkgs.openssl
      ]
    }
    mkdir -p ${secrets}
    chmod 0711 ${secrets}
    rand() { head -c "$1" /dev/urandom | base64 | tr -d '/+=\n'; }

    ${lib.optionalString cfg.bitcoind.rpcAuth.enable ''
      if [ ! -s ${secrets}/rpc-password ]; then
        rand 32 > ${secrets}/rpc-password.tmp
        mv ${secrets}/rpc-password.tmp ${secrets}/rpc-password
      fi
      pw=$(cat ${secrets}/rpc-password)
      # The Knots node's side: a salted HMAC of the password, as share/rpcauth/rpcauth.py makes it.
      if [ ! -s ${secrets}/bitcoind-rpcauth.conf ]; then
        salt=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
        hmac=$(printf '%s' "$pw" | openssl dgst -sha256 -hmac "$salt" -r | cut -d' ' -f1)
        printf 'rpcauth=%s:%s$%s\n' ${lib.escapeShellArg cfg.bitcoind.rpcUser} "$salt" "$hmac" \
          > ${secrets}/bitcoind-rpcauth.conf.tmp
        chmod 0644 ${secrets}/bitcoind-rpcauth.conf.tmp
        mv ${secrets}/bitcoind-rpcauth.conf.tmp ${secrets}/bitcoind-rpcauth.conf
      fi
      # lnd's side, in the "user:password" form of bitcoind.rpccookie (no newline).
      printf '%s:%s' ${lib.escapeShellArg cfg.bitcoind.rpcUser} "$pw" > ${secrets}/rpc-login
    ''}

    if [ ! -s ${secrets}/wallet-password ]; then
      rand 32 > ${secrets}/wallet-password.tmp
      mv ${secrets}/wallet-password.tmp ${secrets}/wallet-password
    fi
  '';

  # Creates the wallet if there is none. lnd answers on REST before a wallet exists.
  initWallet = pkgs.writeShellScript "lightning-fork-wallet-init" ''
    set -eu
    umask 077
    PATH=${
      lib.makeBinPath [
        pkgs.coreutils
        pkgs.curl
        pkgs.jq
      ]
    }
    get() { curl -fsS --max-time 10 --cacert ${tlsCert} "${restUrl}$1"; }

    state=""
    for _ in $(seq 1 300); do
      if [ -s ${tlsCert} ] && out=$(get /v1/state 2>/dev/null); then
        state=$(printf '%s' "$out" | jq -r '.state // "NON_EXISTING"')
        [ "$state" != WAITING_TO_START ] && break
      fi
      sleep 2
    done
    case "$state" in
      "") echo "lnd did not answer on ${restUrl}" >&2; exit 1 ;;
      NON_EXISTING) ;;
      *) echo "wallet exists (lnd state $state)"; exit 0 ;;
    esac

    # The seed is written before the wallet is made from it, so a crash in between does not
    # lose it: a second run uses the seed already on disk.
    if [ ! -s ${secrets}/seed.txt ]; then
      get /v1/genseed | jq -r '.cipher_seed_mnemonic | join(" ")' > ${secrets}/seed.txt.tmp
      [ "$(wc -w < ${secrets}/seed.txt.tmp)" = 24 ] || { echo "genseed gave no 24-word seed" >&2; exit 1; }
      chmod 0400 ${secrets}/seed.txt.tmp
      mv ${secrets}/seed.txt.tmp ${secrets}/seed.txt
    fi

    # The request goes on stdin, so the password is not on a command line.
    jq -n --rawfile pw ${secrets}/wallet-password --rawfile seed ${secrets}/seed.txt \
      '{wallet_password: ($pw | @base64), cipher_seed_mnemonic: ($seed | split(" ") | map(gsub("\\s"; "")) | map(select(. != "")))}' \
      | curl -fsS --max-time 120 --cacert ${tlsCert} -X POST --data-binary @- "${restUrl}/v1/initwallet" > /dev/null
    echo "wallet created; seed saved in ${secrets}/seed.txt"
  '';
in
{
  options.services.lightning-fork = {
    enable = lib.mkEnableOption "Lightning Fork, an lnd for XBT (Bitcoin with BLAKE2b proof of work)";

    package = lib.mkOption {
      type = lib.types.package;
      description = "The Lightning Fork package. The flake's module sets it to the release it pins.";
    };

    network = lib.mkOption {
      type = lib.types.enum [
        "mainnet"
        "testnet4"
        "regtest"
      ];
      default = "mainnet";
      description = "Which network the node runs on. It must be the Knots node's network.";
    };

    blake2bActivationHeight = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.unsigned;
      default = null;
      description = "Regtest only: the node's -testactivationheight=blake2b@N. Leave null on mainnet, where the height is fixed.";
    };

    dataDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/lightning-fork";
      description = "lnd's directory (--lnddir), under /var/lib.";
    };

    secretsDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/lightning-fork-secrets";
      description = "Where the RPC login, the wallet password and the seed are kept, owned by root.";
    };

    user = lib.mkOption {
      type = lib.types.str;
      default = "lightning-fork";
      description = "System user lnd runs as.";
    };

    group = lib.mkOption {
      type = lib.types.str;
      default = "lightning-fork";
      description = "Group of that user.";
    };

    alias = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Node name shown to other nodes.";
    };

    externalIPs = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "203.0.113.5" ];
      description = "Public addresses to announce, so others can open channels to this node.";
    };

    p2p = {
      address = lib.mkOption {
        type = lib.types.str;
        default = "0.0.0.0";
        description = "Address the Lightning peer port listens on.";
      };
      port = lib.mkOption {
        type = lib.types.port;
        default = 9735;
        description = "Lightning peer port.";
      };
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Open the Lightning peer port in the firewall.";
    };

    rpc = {
      address = lib.mkOption {
        type = lib.types.str;
        default = "127.0.0.1";
        description = "Address of lnd's gRPC.";
      };
      port = lib.mkOption {
        type = lib.types.port;
        default = 10009;
        description = "Port of lnd's gRPC.";
      };
    };

    rest = {
      address = lib.mkOption {
        type = lib.types.str;
        default = "127.0.0.1";
        description = "Address of lnd's REST.";
      };
      port = lib.mkOption {
        type = lib.types.port;
        default = 8080;
        description = "Port of lnd's REST.";
      };
    };

    bitcoind = {
      rpcHost = lib.mkOption {
        type = lib.types.str;
        default = "127.0.0.1:8332";
        description = "RPC address of the Knots node (host:port).";
      };

      rpcUser = lib.mkOption {
        type = lib.types.str;
        default = "lightning-fork";
        description = "RPC user name lnd logs in as.";
      };

      rpcAuth = {
        enable = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Make the RPC login at first boot: a password for lnd and an rpcauth line for the Knots node. Turn off to give rpcLoginFile yourself.";
        };

        confFile = lib.mkOption {
          type = lib.types.str;
          readOnly = true;
          default = "${secrets}/bitcoind-rpcauth.conf";
          defaultText = lib.literalExpression ''"''${secretsDir}/bitcoind-rpcauth.conf"'';
          description = ''
            The generated `rpcauth=` line, world-readable (it holds a salted hash, not the
            password). Add `includeconf=<this path>` to the Knots node's bitcoin.conf. rpcauth
            does not turn off the node's cookie, so other users of the cookie keep working.
          '';
        };

        bitcoindService = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "bitcoind-blake2b";
          description = "systemd service of the Knots node that includes confFile. It is started after the login is made.";
        };
      };

      rpcLoginFile = lib.mkOption {
        type = lib.types.str;
        default = "${secrets}/rpc-login";
        defaultText = lib.literalExpression ''"''${secretsDir}/rpc-login"'';
        description = "File holding `user:password` (no newline) for the Knots RPC. Made at first boot when rpcAuth.enable is on.";
      };

      rpcPolling = lib.mkOption {
        type = lib.types.bool;
        default = false;
        description = "Poll the node over RPC for blocks and transactions instead of ZMQ. ZMQ is what the project documents and is lighter; use this only if the node cannot publish ZMQ.";
      };

      zmqBlock = lib.mkOption {
        type = lib.types.str;
        default = "tcp://127.0.0.1:28332";
        description = "The node's zmqpubrawblock address.";
      };

      zmqTx = lib.mkOption {
        type = lib.types.str;
        default = "tcp://127.0.0.1:28333";
        description = "The node's zmqpubrawtx address. It must differ from zmqBlock.";
      };
    };

    extraConfig = lib.mkOption {
      type = lib.types.lines;
      default = "";
      description = "Extra lines for lnd.conf. No secrets: the file is in the Nix store.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.hasPrefix "/var/lib/" cfg.dataDir;
        message = "services.lightning-fork.dataDir must be under /var/lib.";
      }
      {
        assertion = (network == "regtest") == (cfg.blake2bActivationHeight != null);
        message = "services.lightning-fork.blake2bActivationHeight is required on regtest and only there.";
      }
      {
        assertion = cfg.bitcoind.rpcPolling || cfg.bitcoind.zmqBlock != cfg.bitcoind.zmqTx;
        message = "services.lightning-fork.bitcoind: zmqBlock and zmqTx must be different addresses.";
      }
    ];

    users.users.${cfg.user} = {
      isSystemUser = true;
      group = cfg.group;
      home = cfg.dataDir;
      description = "Lightning Fork";
    };
    users.groups.${cfg.group} = { };

    networking.firewall.allowedTCPPorts = lib.optional cfg.openFirewall cfg.p2p.port;

    environment.systemPackages = [ lncli ];

    systemd.services = lib.mkMerge [
      {
      lightning-fork-secrets = {
        description = "Lightning Fork: make the RPC login and the wallet password";
        wantedBy = [ "multi-user.target" ];
        before = [ "lightning-fork.service" ];
        requiredBy = [ "lightning-fork.service" ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = makeSecrets;
        };
      };

      lightning-fork = {
        description = "Lightning Fork (lnd for XBT)";
        wantedBy = [ "multi-user.target" ];
        wants = [ "network-online.target" ];
        after = [ "network-online.target" ];
        serviceConfig = {
          User = cfg.user;
          Group = cfg.group;
          StateDirectory = lib.removePrefix "/var/lib/" cfg.dataDir;
          # So that tls.cert can be read by others; lnd keeps data/ and logs/ at 0700.
          StateDirectoryMode = "0755";
          LoadCredential = [
            "rpc-login:${cfg.bitcoind.rpcLoginFile}"
            "wallet-password:${secrets}/wallet-password"
          ];
          ExecStart = lib.concatStringsSep " " [
            "${cfg.package}/bin/lnd"
            "--configfile=${lndConf}"
            "--lnddir=${cfg.dataDir}"
            "--bitcoind.rpccookie=%d/rpc-login"
            "--wallet-unlock-password-file=%d/wallet-password"
            "--wallet-unlock-allow-create"
          ];
          # "always", not "on-failure": when its health check loses the chain backend (a busy small box
          # whose Knots node answers late), lnd shuts itself down cleanly with exit 0, and "on-failure"
          # then leaves it off for good (seen on a 4 GB box, 2026-12-09).
          Restart = "always";
          RestartSec = 30;
          TimeoutStopSec = 120;
          LimitNOFILE = 65536;

          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectHostname = true;
          ProtectClock = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectKernelLogs = true;
          ProtectControlGroups = true;
          ProtectProc = "invisible";
          RestrictAddressFamilies = [
            "AF_INET"
            "AF_INET6"
            "AF_UNIX"
            "AF_NETLINK"
          ];
          RestrictNamespaces = true;
          RestrictRealtime = true;
          RestrictSUIDSGID = true;
          LockPersonality = true;
          MemoryDenyWriteExecute = true;
          SystemCallArchitectures = "native";
          SystemCallFilter = [
            "@system-service"
            "~@privileged"
          ];
          CapabilityBoundingSet = "";
          UMask = "0022";
        };
      };

      lightning-fork-wallet-init = {
        description = "Lightning Fork: create the wallet on the first start";
        wantedBy = [ "multi-user.target" ];
        after = [ "lightning-fork.service" ];
        requires = [ "lightning-fork.service" ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = initWallet;
          TimeoutStartSec = 900;
          PrivateTmp = true;
          ProtectHome = true;
          NoNewPrivileges = true;
        };
      };
      }
      # The Knots node reads the rpcauth file, so it starts after the file is made.
      (lib.mkIf (cfg.bitcoind.rpcAuth.enable && cfg.bitcoind.rpcAuth.bitcoindService != null) {
        ${cfg.bitcoind.rpcAuth.bitcoindService} = {
          after = [ "lightning-fork-secrets.service" ];
          requires = [ "lightning-fork-secrets.service" ];
        };
        lightning-fork.after = [ "${cfg.bitcoind.rpcAuth.bitcoindService}.service" ];
      })
    ];
  };
}
