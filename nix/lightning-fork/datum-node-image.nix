# Lightning Fork beside datum-node-image's pruned mainnet Knots node (services.bitcoind.blake2b).
#
# Import it in a variant together with nixosModules.lightning-fork. The image's files are not
# changed: the Knots node gets three lines through services.blake2b-node.extraBitcoindConfig.
#   includeconf   the rpcauth line made at first boot (the node keeps its cookie for the gateway)
#   zmqpub...     block and transaction notifications for lnd
{ config, lib, ... }:
let
  lf = config.services.lightning-fork;
in
{
  services.lightning-fork = {
    enable = lib.mkDefault true;
    network = "mainnet";
    openFirewall = lib.mkDefault true;
    bitcoind = {
      rpcHost = "127.0.0.1:8332";
      rpcAuth.bitcoindService = "bitcoind-blake2b";
    };
  };

  services.blake2b-node.extraBitcoindConfig = lib.mkIf lf.enable ''
    includeconf=${lf.bitcoind.rpcAuth.confFile}
    zmqpubrawblock=${lf.bitcoind.zmqBlock}
    zmqpubrawtx=${lf.bitcoind.zmqTx}
  '';
}
