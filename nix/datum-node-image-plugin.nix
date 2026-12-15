# Lightning Stream as a datum-node-image plugin: one plain NixOS module, no flake inputs. The image's
# plugin list pins this repository by commit and imports this file; packages come from the image's pkgs.
#
# It brings Lightning Fork (lnd for XBT) beside the image's Knots node, Tor for lnd's outgoing
# connections to onion peers, and Lightning Stream itself. Everything here is a default an owner's
# own config can change.
{ lib, pkgs, ... }:
{
  imports = [
    ./lightning-fork/module.nix
    ./lightning-fork/datum-node-image.nix
    ./stream/module.nix
  ];

  services.lightning-fork.package = lib.mkDefault (pkgs.callPackage ./lightning-fork/package.nix { });

  # The images are loaded on the box beforehand (the plugin does not pull them).
  services.lightning-stream = {
    enable = lib.mkDefault true;
    pull = lib.mkDefault false;
  };

  services.tor = {
    enable = lib.mkDefault true;
    client.enable = lib.mkDefault true;
  };

  # At normal priority, not mkDefault: lnd.conf lines from the owner's own config are added to these
  # instead of replacing them (a mkDefault definition is dropped as soon as any other one exists).
  services.lightning-fork.extraConfig = ''
    [tor]
    tor.active=true
    tor.socks=127.0.0.1:9050
    tor.skip-proxy-for-clearnet-targets=true
  '';
}
