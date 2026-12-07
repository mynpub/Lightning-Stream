{
  description = "datum-node-image with Lightning Fork and Lightning Stream beside its node (a variant built from the image's flake)";

  inputs = {
    # The image this variant extends, at a signed release tag.
    datum-node-image.url = "github:chrisguida/datum-node-image/v2026.11.1-rc4";
    # This repository, for nix/stream/module.nix and the compose file and pins it reads.
    # Before a push: --override-input lightning-stream path:/path/to/checkout
    lightning-stream = {
      url = "github:AwokenLazarus/Lightning-Stream";
      flake = false;
    };
  };

  outputs =
    { datum-node-image, lightning-stream, ... }:
    let
      system = "x86_64-linux";
      host = datum-node-image.nixosConfigurations.blake2b-vps-image.extendModules {
        modules = [
          # The Lightning node the app pays from and is paid to, wired to the image's node.
          "${lightning-stream}/nix/lightning-fork/module.nix"
          "${lightning-stream}/nix/lightning-fork/datum-node-image.nix"
          (
            { pkgs, lib, ... }:
            {
              services.lightning-fork.package = lib.mkDefault (
                pkgs.callPackage "${lightning-stream}/nix/lightning-fork/package.nix" { }
              );
            }
          )
          "${lightning-stream}/nix/stream/module.nix"
          { services.lightning-stream.enable = true; }
        ];
      };
      images = host.config.system.build.images;
    in
    {
      nixosConfigurations.datum-node-image-stream = host;
      packages.${system} = {
        image-generic = images.generic;
        image-generic-qcow2 = images.generic-qcow2;
        default = images.generic-qcow2;
      };
    };
}
