{
  description = "Lightning Fork (lnd for XBT, Bitcoin with BLAKE2b proof of work): package and NixOS module";

  inputs = {
    # The nixpkgs revision datum-node-image v2026.11.1-rc4 is built with.
    nixpkgs.url = "github:NixOS/nixpkgs/d4f25a3e562008648d45bcf2d70bcc7422cad84e";
    # For its Bitcoin Knots build (the test's backend) and the variant below.
    datum-node-image = {
      url = "github:chrisguida/datum-node-image/v2026.11.1-rc4";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      datum-node-image,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      overlays.default = final: _prev: { lightning-fork = final.callPackage ./package.nix { }; };

      packages = forAll (pkgs: rec {
        lnd = pkgs.callPackage ./package.nix { };
        default = lnd;
      });

      nixosModules.lightning-fork =
        { pkgs, lib, ... }:
        {
          imports = [ ./module.nix ];
          services.lightning-fork.package =
            lib.mkDefault
              self.packages.${pkgs.stdenv.hostPlatform.system}.lnd;
        };
      # The wiring for datum-node-image's mainnet node; import with the module above.
      nixosModules.datum-node-image = ./datum-node-image.nix;
      nixosModules.default = self.nixosModules.lightning-fork;

      # The image with Lightning Fork beside its node, to evaluate or build the variant.
      nixosConfigurations.datum-node-image-lightning-fork =
        datum-node-image.nixosConfigurations.blake2b-vps-image.extendModules
          {
            modules = [
              self.nixosModules.lightning-fork
              self.nixosModules.datum-node-image
            ];
          };

      checks = nixpkgs.lib.genAttrs [ "x86_64-linux" ] (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          lnd = self.packages.${system}.lnd;
          module = import ./test.nix {
            inherit pkgs;
            module = self.nixosModules.lightning-fork;
            knots = datum-node-image.packages.${system}.bitcoind-knots-bin;
          };
        }
      );
    };
}
