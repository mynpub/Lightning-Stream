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

  # The images come from the project's registry by the digests packaging/images.lock pins: pulled at each
  # start, a no-op once they are on the box. A box that has them loaded already can set pull = false.
  services.lightning-stream = {
    enable = lib.mkDefault true;
    pull = lib.mkDefault true;
    # the image's plugin loader comes with the setup page's /api/session (204 or 401)
    web.sessionCheckPath = lib.mkDefault "/api/session";
    # sellers' own pages over HTTPS on their ports, behind the setup page's login (the pinned images take
    # XBT_UI_APP_BIND_PORTS)
    web.sellerPages = lib.mkDefault true;
    # room to be paid is bought from the default peer's shop (the pinned images have the Sell page's card)
    leaseShop = lib.mkDefault "npub1kqdrfmfg6mg52sy3ehu4vv7m3fjpa0830rhjdmvqrf09u3t3724q8cwr6a";
  };

  services.tor = {
    enable = lib.mkDefault true;
    client.enable = lib.mkDefault true;
  };

  # At normal priority, not mkDefault: lnd.conf lines from the owner's own config are added to these
  # instead of replacing them (a mkDefault definition is dropped as soon as any other one exists).
  # Large channels: a deposit becomes one channel of its whole size, and without these lnd refuses to open
  # one above 16,777,215 sats. 10 XBT is what the node the app opens to accepts.
  services.lightning-fork.extraConfig = ''
    [Application Options]
    maxchansize=1000000000

    [protocol]
    protocol.wumbo-channels=true

    [tor]
    tor.active=true
    tor.socks=127.0.0.1:9050
    tor.skip-proxy-for-clearnet-targets=true
  '';
}
