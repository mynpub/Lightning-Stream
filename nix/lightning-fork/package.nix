# Lightning Fork: lnd for XBT, Bitcoin with BLAKE2b proof of work.
#
# Built like the project's `make release-install`: release build tags, no cgo, stripped.
# A release build signs with SIGHASH_UNIFIED; a dev build would refuse to start on mainnet.
{
  lib,
  buildGoModule,
  go_1_26,
  fetchFromGitHub,
}:
let
  rev = "d45c5fc1f5ccd0bc0dea4867154b54d1d874ad2f";
in
(buildGoModule.override { go = go_1_26; }) (finalAttrs: {
  pname = "lightning-fork";
  version = "0.21.8-beta-blake2b.24.6";

  src = fetchFromGitHub {
    owner = "paulscode";
    repo = "lightning-fork";
    tag = "v${finalAttrs.version}";
    hash = "sha256-+HgOnGeisdHKMx1EsXIWhacTJ/hcW4oZ9V1hdN0U2ow=";
  };

  vendorHash = "sha256-in3dLSZmwIPGdzXsejAHJ6ZRn1wfW/rl+Ih0f44vs7Q=";

  subPackages = [
    "cmd/lnd"
    "cmd/lncli"
  ];

  env.CGO_ENABLED = 0;

  # RELEASE_TAGS in make/release_flags.mk
  tags = [
    "autopilotrpc"
    "signrpc"
    "walletrpc"
    "chainrpc"
    "invoicesrpc"
    "watchtowerrpc"
    "neutrinorpc"
    "monitoring"
    "peersrpc"
    "offersrpc"
    "bridgerpc"
    "kvdb_postgres"
    "kvdb_etcd"
    "kvdb_sqlite"
  ];

  ldflags = [
    "-s"
    "-w"
    "-X github.com/lightningnetwork/lnd/build.Commit=v${finalAttrs.version}"
    "-X github.com/lightningnetwork/lnd/build.CommitHash=${rev}"
  ];

  # The unit tests need a bitcoind and take long; the module test runs the daemon instead.
  doCheck = false;

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    $out/bin/lnd --version | grep -F ${finalAttrs.version}
    $out/bin/lncli --version | grep -F ${finalAttrs.version}
    runHook postInstallCheck
  '';

  passthru = { inherit rev; };

  meta = {
    description = "Lightning Fork, an lnd for Bitcoin with BLAKE2b proof of work (XBT)";
    homepage = "https://github.com/paulscode/lightning-fork";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "lnd";
  };
})
