# Third-party notices

Lightning Stream is licensed under MIT or Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`). It includes, links against, or builds on the work
below. Each keeps its own licence and copyright.

## Included in this repository

### Bitcoin Knots: UnifiedSighash test vectors

`vectors/unified_sighash.json` is copied unchanged from Bitcoin Knots,
`src/test/data/unified_sighash.json` (branch `29.x-knots`,
<https://github.com/bitcoinknots/bitcoin>). It is used under the MIT licence:

```text
The MIT License (MIT)

Copyright (c) 2009-2025 The Bitcoin Core developers
Copyright (c) 2009-2025 Bitcoin Developers

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

`vectors/unified_sighash_ext.json` (annex and codeseparator cases) is our own selection of
cases, whose expected hashes were computed by Knots' Python implementation
(`test/functional/test_framework/script.py`, `UnifiedSignatureHash`) through
`scripts/gen_unified_sighash_ext.py`. That script imports Knots' test framework from a Knots
checkout and copies none of it.

`vectors/blake2b_regtest.json` holds block headers captured from a Bitcoin Knots BLAKE2b regtest node
(v29.4.1.knots20260508rc2), and `vectors/mainnet_headers_961630.json` holds XBT mainnet headers
961630 to 961700 read from a Knots v29.4.2 node: recorded chain data, used to test the header code.

### Bitcoin Knots: rules and constants ported into the Rust

These files are our own Rust, written to give the same results as Knots' C++ (MIT, the notice
above). They follow its code closely enough that the credit and the notice belong here:

* `crates/xbt-primitives/src/sighash.rs`: the unified opt-in signature hash (`SIGHASH_UNIFIED`,
  flag 0x20; 0x21 is `SIGHASH_ALL` with it). The rule is by Kyle Santiago (Knots pull request
  357, branch `hf-sighash-opt-in`, released in Knots 29.4.1) and is specified in Knots'
  `doc/unified-sighash.md`. The port came by way of our Python reference (`xbt402/tx.py`).
* `crates/xbt-primitives/src/header.rs`: the difficulty rules of Knots' `src/pow.cpp`
  (`GetNextWorkRequired`, `CalculateNextWorkRequired`, `PermittedDifficultyTransition`), the
  header checks named in that file's comments, and three mainnet constants taken from Knots'
  chain parameters: the fork height 961,640, the assumed-valid block 964,264 and the minimum
  chain work. The BLAKE2b proof of work itself is by Luke Dashjr (Knots pull requests 359 and
  385, released in Knots 29.4.1).
* `crates/xbt402/src/maturity.rs` and `crates/xbt-primitives/src/script.rs` restate Knots'
  coinbase-maturity relay rule and the output and push limits of BIP 110 (Dathon Ohm), which
  Knots enforces on XBT.

### electrs: BLAKE2b header v2

The BLAKE2b header code (`crates/xbt-primitives/src/header.rs`: the 164-byte v2 header and its
staged hash) was written for this project. It is a port of `headerv2.rs`, a file of our own
header-v2 patch to electrs 0.11.1 (`patches/electrs-0.11.1-header-v2.patch` in
<https://github.com/AwokenLazarus/Bitcoin>, MIT), by way of our Python reference implementation.
electrs itself (<https://github.com/romanz/electrs>, MIT licence, Copyright (C) 2018, Roman
Zeyde) is not copied here. (The light client that spoke electrs' Electrum protocol,
`crates/xbt-electrum`, was removed from this tree in October 2026.)

### ureq (vendored, with one patch)

`vendor/ureq` is the source of ureq 2.12.1 (<https://github.com/algesten/ureq>) as published on
crates.io, by Martin Algesten and Jacob Hoffman-Andrews, under MIT or Apache-2.0. Its licence
files are kept beside it (`vendor/ureq/LICENSE-MIT`, Copyright (c) 2019 Martin Algesten;
`vendor/ureq/LICENSE-APACHE`). It is not ours. We changed three things, each marked in the file
and listed in `vendor/ureq/XBT-PATCH.md`: `src/chunked/decoder.rs` reports a chunked body cut
short as an error (nine added lines), `src/lib.rs` gains one constant that marks this copy, and
`Cargo.toml` drops the example and test targets whose files are not vendored. The workspace uses
this copy through `[patch.crates-io]`.

### libsecp256k1

All secp256k1 signing and verification runs in libsecp256k1 (<https://github.com/bitcoin-core/secp256k1>,
MIT licence, Copyright (c) 2013 Pieter Wuille), which the `secp256k1-sys` crate bundles and builds
from source.

### Lightning Fork lab: node command lines

`scripts/ln_rail/compose.ln_rail.yml` repeats, for the nodes `lf1` and `lf2`, the node command
lines of the Lightning Fork regtest lab (<https://github.com/paulscode/lightning-fork-lab>, by
Paul Lamb, commit `a5cadc5`) and adds flags to them; `scripts/ln_ticket/compose.yml` adds two
nodes with the same settings. The lab itself is cloned when a regtest script runs and is not in
this tree. At that commit the lab repository carries no licence file, so no licence covers those
lines. They are a list of lnd options, kept to what the overlay needs, and are credited here.

### FlyTheElephant's and CONVOY's datum_gateway (vendored, with our changes), and the C libraries it links

The Stream Gateway, which powers mining (hashrate) rental, is built on FlyTheElephant's datum_gateway
(<https://github.com/FlyTheElephant1/datum_gateway>), with Lightning Stream's job masking added. CONVOY's
`datum_gateway`, which FlyTheElephant's builds on, is credited below and in the image's NOTICE.

`third_party/datum_gateway` is FlyTheElephant's `datum_gateway` (<https://github.com/FlyTheElephant1/datum_gateway>,
master at commit 280cf54), merged with CONVOY's `datum_gateway` (<https://github.com/CONVOYMining/datum_gateway>,
commit 971af86), the fork it descends from: OCEAN's datum_gateway as CONVOY maintains it, with FlyTheElephant's
performance and logging changes. MIT licence, Copyright (c) 2024-2026 Bitcoin Ocean, LLC, Jason Hughes, and
individual contributors (`third_party/datum_gateway/LICENSE`, the same text in both). Until 0.2.6 it was
CONVOY's 971af86 alone; that tree's first commit here is upstream's unchanged. The move to FlyTheElephant's
base is one commit with no change of ours in it (the merge, and how its three conflicts were resolved, is in
its message); our changes follow as separate commits (every job masked with a key the gateway holds,
`/xbt/job`, gateway-held keys on pool jobs, a build name, FlyTheElephant's share log and node-side check
reading the unmasked block, and the late-coinbaser fix from the Lazarus Pool's review of FlyTheElephant's gateway). The licence grants no right to the DATUM name or other marks of their
owners: the product calls it "Stream Gateway (DATUM-compatible)". `scripts/datum_gateway_build.sh` links it
statically, in the `xbt-datum-gateway` image only, with libsodium 1.0.20 (ISC), jansson 2.14 (MIT), libcurl
8.11.1 (curl licence), libmicrohttpd 1.0.1 (GNU LGPL 2.1 or later, or eCos) and argp-standalone 1.5.0 (GNU
Library GPL 2 or later), each from a pinned source checked by its hash, and with musl (MIT) through zig. The
image carries each licence text (argp-standalone's as the FSF publishes it, and musl's copyright notice) and a
NOTICE naming the commit it was built from in `/usr/share/xbt-datum-gateway/`; the workflow that publishes the images keeps the two LGPL
libraries' exact source tarballs (`scripts/datum_gateway_sources.sh`, checked against the build script's pins),
and the GitHub release of the version that ships the image (`v0.2.0` for 0.2.0) attaches them with
`SHA256SUMS-datum-gateway-lgpl`; its OCI licence label is
`MIT AND ISC AND curl AND (LGPL-2.1-or-later OR eCos-2.0) AND LGPL-2.0-or-later AND (MIT OR Apache-2.0)`. The
LGPL libraries' source is pinned in that script, which with this repository's source lets anyone rebuild the
gateway or relink it against modified versions of them.

### DB-IP: IP to Country Lite (data, in the VPN image)

The `xbt-vpn` image carries DB-IP's "IP to Country Lite" table (<https://db-ip.com>), licensed under the
Creative Commons Attribution 4.0 International licence (<https://creativecommons.org/licenses/by/4.0/>),
unmodified, in `/usr/share/xbt-vpn/` with an ATTRIBUTION file naming its month. The VPN page credits it
("IP geolocation by DB-IP", linked, with the licence) wherever an exit's checked country is shown. The image's
OCI licence label is `(MIT OR Apache-2.0) AND CC-BY-4.0`.

## Rust libraries

The binaries and libraries built from this workspace link the crates below (normal and build
dependencies, all targets). Their licence texts must accompany any binary you distribute. The
table is generated from `cargo tree`, sorted by name and version; after a change to `Cargo.lock`:

```bash
scripts/third_party_table.py           # rewrite the table
scripts/third_party_table.py --check   # exit 1 if it is stale
```

| crate | version | licence |
|---|---|---|
| [adler2](https://github.com/oyvindln/adler2) | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [aead](https://github.com/RustCrypto/traits) | 0.5.2 | MIT OR Apache-2.0 |
| [aes](https://github.com/RustCrypto/block-ciphers) | 0.8.4 | MIT OR Apache-2.0 |
| [aes-gcm](https://github.com/RustCrypto/AEADs) | 0.10.3 | Apache-2.0 OR MIT |
| [ahash](https://github.com/tkaitchuck/ahash) | 0.8.12 | MIT OR Apache-2.0 |
| [android_system_properties](https://github.com/nical/android_system_properties) | 0.1.6 | MIT OR Apache-2.0 |
| [anstream](https://github.com/rust-cli/anstyle.git) | 1.0.0 | MIT OR Apache-2.0 |
| [anstyle](https://github.com/rust-cli/anstyle.git) | 1.0.14 | MIT OR Apache-2.0 |
| [anstyle-parse](https://github.com/rust-cli/anstyle.git) | 1.0.0 | MIT OR Apache-2.0 |
| [anstyle-query](https://github.com/rust-cli/anstyle.git) | 1.1.5 | MIT OR Apache-2.0 |
| [anstyle-wincon](https://github.com/rust-cli/anstyle.git) | 3.0.11 | MIT OR Apache-2.0 |
| [arc-swap](https://github.com/vorner/arc-swap) | 1.9.3 | MIT OR Apache-2.0 |
| [arrayvec](https://github.com/bluss/arrayvec) | 0.7.8 | MIT OR Apache-2.0 |
| [asn1-rs](https://github.com/rusticata/asn1-rs.git) | 0.7.2 | MIT OR Apache-2.0 |
| [asn1-rs-derive](https://github.com/rusticata/asn1-rs.git) | 0.6.0 | MIT OR Apache-2.0 |
| [asn1-rs-impl](https://github.com/rusticata/asn1-rs.git) | 0.2.0 | MIT/Apache-2.0 |
| [async-trait](https://github.com/dtolnay/async-trait) | 0.1.92 | MIT OR Apache-2.0 |
| [async_io_stream](https://github.com/najamelan/async_io_stream) | 0.3.3 | Unlicense |
| [atomic-waker](https://github.com/smol-rs/atomic-waker) | 1.1.2 | Apache-2.0 OR MIT |
| [attohttpc](https://github.com/sbstp/attohttpc) | 0.30.1 | MPL-2.0 |
| [autocfg](https://github.com/cuviper/autocfg) | 1.5.1 | Apache-2.0 OR MIT |
| [backon](https://github.com/Xuanwo/backon) | 1.6.0 | Apache-2.0 |
| [base16ct](https://github.com/RustCrypto/formats) | 1.0.0 | Apache-2.0 OR MIT |
| [base64](https://github.com/marshallpierce/rust-base64) | 0.22.1 | MIT OR Apache-2.0 |
| [base64](https://github.com/marshallpierce/rust-base64) | 0.23.1 | MIT OR Apache-2.0 |
| [base64ct](https://github.com/RustCrypto/formats) | 1.8.3 | Apache-2.0 OR MIT |
| [bitflags](https://github.com/bitflags/bitflags) | 2.13.2 | MIT OR Apache-2.0 |
| [blake2](https://github.com/RustCrypto/hashes) | 0.10.6 | MIT OR Apache-2.0 |
| [blake3](https://github.com/BLAKE3-team/BLAKE3) | 1.8.7 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception |
| [block-buffer](https://github.com/RustCrypto/utils) | 0.10.4 | MIT OR Apache-2.0 |
| [block-buffer](https://github.com/RustCrypto/utils) | 0.12.1 | MIT OR Apache-2.0 |
| [block2](https://github.com/madsmtm/objc2) | 0.6.2 | MIT |
| [boringtun](https://github.com/cloudflare/boringtun) | 0.7.1 | BSD-3-Clause |
| [bumpalo](https://github.com/fitzgen/bumpalo) | 3.20.3 | MIT OR Apache-2.0 |
| [bytes](https://github.com/tokio-rs/bytes) | 1.12.1 | MIT |
| [cc](https://github.com/rust-lang/cc-rs) | 1.5.1 | MIT OR Apache-2.0 |
| [cesu8](https://github.com/emk/cesu8-rs) | 1.1.0 | Apache-2.0/MIT |
| [cfg-if](https://github.com/rust-lang/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |
| [cfg_aliases](https://github.com/katharostech/cfg_aliases) | 0.2.2 | MIT |
| [chacha20](https://github.com/RustCrypto/stream-ciphers) | 0.9.1 | Apache-2.0 OR MIT |
| [chacha20](https://github.com/RustCrypto/stream-ciphers) | 0.10.2 | MIT OR Apache-2.0 |
| [chacha20poly1305](https://github.com/RustCrypto/AEADs/tree/master/chacha20poly1305) | 0.10.1 | Apache-2.0 OR MIT |
| [chrono](https://github.com/chronotope/chrono) | 0.4.45 | MIT OR Apache-2.0 |
| [cipher](https://github.com/RustCrypto/traits) | 0.4.4 | MIT OR Apache-2.0 |
| [clap](https://github.com/clap-rs/clap) | 4.6.7 | MIT OR Apache-2.0 |
| [clap_builder](https://github.com/clap-rs/clap) | 4.6.7 | MIT OR Apache-2.0 |
| [clap_derive](https://github.com/clap-rs/clap) | 4.6.7 | MIT OR Apache-2.0 |
| [clap_lex](https://github.com/clap-rs/clap) | 1.1.1 | MIT OR Apache-2.0 |
| [cmov](https://github.com/RustCrypto/utils) | 0.5.4 | Apache-2.0 OR MIT |
| [cobs](https://github.com/jamesmunns/cobs.rs) | 0.3.0 | MIT OR Apache-2.0 |
| [colorchoice](https://github.com/rust-cli/anstyle.git) | 1.0.5 | MIT OR Apache-2.0 |
| [combine](https://github.com/Marwes/combine) | 4.6.9 | MIT |
| [const-oid](https://github.com/RustCrypto/formats) | 0.10.2 | Apache-2.0 OR MIT |
| [constant_time_eq](https://github.com/cesarb/constant_time_eq) | 0.4.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| [convert_case](https://github.com/rutrum/convert-case) | 0.10.0 | MIT |
| [cordyceps](https://github.com/hawkw/mycelium) | 0.3.5 | MIT |
| [core-foundation](https://github.com/servo/core-foundation-rs) | 0.10.1 | MIT OR Apache-2.0 |
| [core-foundation-sys](https://github.com/servo/core-foundation-rs) | 0.8.7 | MIT OR Apache-2.0 |
| [cpufeatures](https://github.com/RustCrypto/utils) | 0.2.17 | MIT OR Apache-2.0 |
| [cpufeatures](https://github.com/RustCrypto/utils) | 0.3.1 | MIT OR Apache-2.0 |
| [crc32fast](https://github.com/srijs/rust-crc32fast) | 1.5.2 | MIT OR Apache-2.0 |
| [crossbeam-utils](https://github.com/crossbeam-rs/crossbeam) | 0.8.23 | MIT OR Apache-2.0 |
| [crypto-common](https://github.com/RustCrypto/traits) | 0.1.7 | MIT OR Apache-2.0 |
| [crypto-common](https://github.com/RustCrypto/traits) | 0.2.2 | MIT OR Apache-2.0 |
| [ctr](https://github.com/RustCrypto/block-modes) | 0.9.2 | MIT OR Apache-2.0 |
| [ctutils](https://github.com/RustCrypto/utils) | 0.4.7 | Apache-2.0 OR MIT |
| [curve25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek/tree/main/curve25519-dalek) | 4.1.3 | BSD-3-Clause |
| [curve25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek/tree/main/curve25519-dalek) | 5.0.0 | BSD-3-Clause |
| [curve25519-dalek-derive](https://github.com/dalek-cryptography/curve25519-dalek) | 0.1.1 | MIT/Apache-2.0 |
| [dashmap](https://github.com/xacrimon/dashmap) | 6.2.1 | MIT |
| [data-encoding](https://github.com/ia0/data-encoding) | 2.11.1 | MIT |
| [data-encoding-macro](https://github.com/ia0/data-encoding) | 0.1.21 | MIT |
| [data-encoding-macro-internal](https://github.com/ia0/data-encoding) | 0.1.19 | MIT |
| [der](https://github.com/RustCrypto/formats) | 0.8.3 | Apache-2.0 OR MIT |
| [der-parser](https://github.com/rusticata/der-parser.git) | 10.0.0 | MIT OR Apache-2.0 |
| [deranged](https://github.com/jhpratt/deranged) | 0.5.8 | MIT OR Apache-2.0 |
| [derive_more](https://github.com/JelteF/derive_more) | 2.1.1 | MIT |
| [derive_more-impl](https://github.com/JelteF/derive_more) | 2.1.1 | MIT |
| [diatomic-waker](https://github.com/asynchronics/diatomic-waker) | 0.2.3 | MIT OR Apache-2.0 |
| [digest](https://github.com/RustCrypto/traits) | 0.10.7 | MIT OR Apache-2.0 |
| [digest](https://github.com/RustCrypto/traits) | 0.11.3 | MIT OR Apache-2.0 |
| [dispatch2](https://github.com/madsmtm/objc2) | 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| [displaydoc](https://github.com/yaahc/displaydoc) | 0.2.7 | MIT OR Apache-2.0 |
| [dlopen2](https://github.com/OpenByteDev/dlopen2) | 0.8.2 | MIT |
| [ed25519](https://github.com/RustCrypto/signatures/tree/master/ed25519) | 2.2.3 | Apache-2.0 OR MIT |
| [ed25519](https://github.com/RustCrypto/signatures) | 3.0.0 | Apache-2.0 OR MIT |
| [ed25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek) | 2.2.0 | BSD-3-Clause |
| [ed25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek) | 3.0.0 | BSD-3-Clause |
| [enum-assoc](https://github.com/Eolu/enum-assoc) | 1.4.1 | MIT OR Apache-2.0 |
| [equivalent](https://github.com/indexmap-rs/equivalent) | 1.0.2 | Apache-2.0 OR MIT |
| [errno](https://github.com/lambda-fairy/rust-errno) | 0.3.14 | MIT OR Apache-2.0 |
| [etherparse](https://github.com/JulianSchmid/etherparse) | 0.20.3 | MIT OR Apache-2.0 |
| [fallible-iterator](https://github.com/sfackler/rust-fallible-iterator) | 0.3.0 | MIT/Apache-2.0 |
| [fallible-streaming-iterator](https://github.com/sfackler/fallible-streaming-iterator) | 0.1.9 | MIT/Apache-2.0 |
| [fastrand](https://github.com/smol-rs/fastrand) | 2.5.0 | Apache-2.0 OR MIT |
| [fiat-crypto](https://github.com/mit-plv/fiat-crypto) | 0.2.9 | MIT OR Apache-2.0 OR BSD-1-Clause |
| [fiat-crypto](https://github.com/mit-plv/fiat-crypto) | 0.3.0 | MIT OR Apache-2.0 OR BSD-1-Clause |
| [find-msvc-tools](https://github.com/rust-lang/cc-rs) | 0.1.14 | MIT OR Apache-2.0 |
| [flate2](https://github.com/rust-lang/flate2-rs) | 1.1.10 | MIT OR Apache-2.0 |
| [fnv](https://github.com/servo/rust-fnv) | 1.0.7 | Apache-2.0 / MIT |
| [foldhash](https://github.com/orlp/foldhash) | 0.2.0 | Zlib |
| [form_urlencoded](https://github.com/servo/rust-url) | 1.2.2 | MIT OR Apache-2.0 |
| [fst](https://github.com/BurntSushi/fst) | 0.4.7 | Unlicense/MIT |
| [futures](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-buffered](https://github.com/conradludgate/futures-buffered) | 0.2.13 | MIT |
| [futures-channel](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-core](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-executor](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-io](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-lite](https://github.com/smol-rs/futures-lite) | 2.6.1 | Apache-2.0 OR MIT |
| [futures-macro](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-sink](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-task](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-util](https://github.com/rust-lang/futures-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [generator](https://github.com/Xudong-Huang/generator-rs.git) | 0.8.11 | MIT/Apache-2.0 |
| [generic-array](https://github.com/fizyk20/generic-array.git) | 0.14.7 | MIT |
| [getrandom](https://github.com/rust-random/getrandom) | 0.2.17 | MIT OR Apache-2.0 |
| [getrandom](https://github.com/rust-random/getrandom) | 0.4.3 | MIT OR Apache-2.0 |
| [ghash](https://github.com/RustCrypto/universal-hashes) | 0.5.1 | Apache-2.0 OR MIT |
| [gloo-timers](https://github.com/rustwasm/gloo/tree/master/crates/timers) | 0.3.0 | MIT OR Apache-2.0 |
| [h2](https://github.com/hyperium/h2) | 0.4.20 | MIT |
| [hashbrown](https://github.com/rust-lang/hashbrown) | 0.14.5 | MIT OR Apache-2.0 |
| [hashbrown](https://github.com/rust-lang/hashbrown) | 0.17.1 | MIT OR Apache-2.0 |
| [hashlink](https://github.com/kyren/hashlink) | 0.9.1 | MIT OR Apache-2.0 |
| [heck](https://github.com/withoutboats/heck) | 0.5.0 | MIT OR Apache-2.0 |
| [hex](https://github.com/KokaKiwi/rust-hex) | 0.4.3 | MIT OR Apache-2.0 |
| [hmac](https://github.com/RustCrypto/MACs) | 0.12.1 | MIT OR Apache-2.0 |
| [http](https://github.com/hyperium/http) | 1.5.0 | MIT OR Apache-2.0 |
| [http-body](https://github.com/hyperium/http-body) | 1.1.0 | MIT |
| [http-body-util](https://github.com/hyperium/http-body) | 0.1.5 | MIT |
| [httparse](https://github.com/seanmonstar/httparse) | 1.10.1 | MIT OR Apache-2.0 |
| [httpdate](https://github.com/pyfisch/httpdate) | 1.0.3 | MIT OR Apache-2.0 |
| [hybrid-array](https://github.com/RustCrypto/hybrid-array) | 0.4.15 | MIT OR Apache-2.0 |
| [hyper](https://github.com/hyperium/hyper) | 1.12.0 | MIT |
| [hyper-rustls](https://github.com/rustls/hyper-rustls) | 0.27.10 | Apache-2.0 OR ISC OR MIT |
| [hyper-util](https://github.com/hyperium/hyper-util) | 0.1.21 | MIT |
| [iana-time-zone](https://github.com/strawlab/iana-time-zone) | 0.1.65 | MIT OR Apache-2.0 |
| [iana-time-zone-haiku](https://github.com/strawlab/iana-time-zone) | 0.1.2 | MIT OR Apache-2.0 |
| [icu_collections](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_locale_core](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_normalizer](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_normalizer_data](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_properties](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_properties_data](https://github.com/unicode-org/icu4x) | 2.3.0 | Unicode-3.0 |
| [icu_provider](https://github.com/unicode-org/icu4x) | 2.3.1 | Unicode-3.0 |
| [identity-hash](https://github.com/offsetting/identity-hash) | 0.1.0 | Apache-2.0 OR MIT |
| [idna](https://github.com/servo/rust-url/) | 1.1.0 | MIT OR Apache-2.0 |
| [idna_adapter](https://github.com/hsivonen/idna_adapter) | 1.2.2 | Apache-2.0 OR MIT |
| [igd-next](https://github.com/dariusc93/rust-igd) | 0.17.1 | MIT |
| [indexmap](https://github.com/indexmap-rs/indexmap) | 2.14.2 | Apache-2.0 OR MIT |
| [inout](https://github.com/RustCrypto/utils) | 0.1.4 | MIT OR Apache-2.0 |
| [ip_network](https://github.com/JakubOnderka/ip_network) | 0.4.1 | BSD-2-Clause |
| [ip_network_table](https://github.com/JakubOnderka/ip_network_table) | 0.2.0 | BSD-2-Clause |
| [ip_network_table-deps-treebitmap](https://github.com/JakubOnderka/treebitmap) | 0.5.0 | MIT |
| [ipconfig](https://github.com/liranringel/ipconfig) | 0.3.4 | MIT/Apache-2.0 |
| [ipnet](https://github.com/krisprice/ipnet) | 2.12.2 | MIT OR Apache-2.0 |
| [ipstack](https://github.com/narrowlink/ipstack) | 1.0.1, vendored with a patch (`vendor/ipstack`) | Apache-2.0 |
| [iroh](https://github.com/n0-computer/iroh) | 1.4.1, vendored with a patch (`vendor/iroh`) | MIT OR Apache-2.0 |
| [iroh-base](https://github.com/n0-computer/iroh) | 1.4.1 | MIT OR Apache-2.0 |
| [iroh-dns](https://github.com/n0-computer/iroh) | 1.4.1 | MIT OR Apache-2.0 |
| [iroh-metrics](https://github.com/n0-computer/iroh-metrics) | 1.0.2 | MIT OR Apache-2.0 |
| [iroh-metrics-derive](https://github.com/n0-computer/iroh-metrics) | 1.0.1 | MIT OR Apache-2.0 |
| [iroh-relay](https://github.com/n0-computer/iroh) | 1.4.1 | MIT OR Apache-2.0 |
| [is_terminal_polyfill](https://github.com/polyfill-rs/is_terminal_polyfill) | 1.70.2 | MIT OR Apache-2.0 |
| [itoa](https://github.com/dtolnay/itoa) | 1.0.18 | MIT OR Apache-2.0 |
| [jni](https://github.com/jni-rs/jni-rs) | 0.21.1 | MIT/Apache-2.0 |
| [jni](https://github.com/jni-rs/jni-rs) | 0.22.4 | MIT OR Apache-2.0 |
| [jni-macros](https://github.com/jni-rs/jni-rs) | 0.22.4 | MIT OR Apache-2.0 |
| [jni-sys](https://github.com/jni-rs/jni-sys) | 0.3.1 | MIT OR Apache-2.0 |
| [jni-sys](https://github.com/jni-rs/jni-sys) | 0.4.1 | MIT OR Apache-2.0 |
| [jni-sys-macros](https://github.com/jni-rs/jni-sys) | 0.4.1 | MIT OR Apache-2.0 |
| [js-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys) | 0.3.105 | MIT OR Apache-2.0 |
| [lazy_static](https://github.com/rust-lang-nursery/lazy-static.rs) | 1.5.1 | MIT OR Apache-2.0 |
| [libc](https://github.com/rust-lang/libc) | 0.2.189 | MIT OR Apache-2.0 |
| [libsqlite3-sys](https://github.com/rusqlite/rusqlite) | 0.30.1 | MIT |
| [litemap](https://github.com/unicode-org/icu4x) | 0.8.3 | Unicode-3.0 |
| [lock_api](https://github.com/Amanieu/parking_lot) | 0.4.14 | MIT OR Apache-2.0 |
| [log](https://github.com/rust-lang/log) | 0.4.34 | MIT OR Apache-2.0 |
| [loom](https://github.com/tokio-rs/loom) | 0.7.2 | MIT |
| [lru](https://github.com/jeromefroe/lru-rs.git) | 0.18.5 | MIT |
| [lru-slab](https://github.com/Ralith/lru-slab) | 0.1.3 | MIT OR Apache-2.0 OR Zlib |
| [mac-addr](https://github.com/shellrow/mac-addr) | 0.3.0 | MIT |
| [matchers](https://github.com/hawkw/matchers) | 0.2.0 | MIT |
| [memchr](https://github.com/BurntSushi/memchr) | 2.8.3 | Unlicense OR MIT |
| [memmap2](https://github.com/RazrFalcon/memmap2-rs) | 0.9.12 | MIT OR Apache-2.0 |
| [minimal-lexical](https://github.com/Alexhuszagh/minimal-lexical) | 0.2.1 | MIT/Apache-2.0 |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [mio](https://github.com/tokio-rs/mio) | 1.2.4 | MIT |
| [n0-dns-resolver](https://github.com/n0-computer/iroh) | 0.1.0 | MIT OR Apache-2.0 |
| [n0-error](https://github.com/n0-computer/n0-error) | 1.0.1 | MIT OR Apache-2.0 |
| [n0-error-macros](https://github.com/n0-computer/n0-error) | 1.0.1 | MIT OR Apache-2.0 |
| [n0-future](https://github.com/n0-computer/n0-future) | 0.3.2 | MIT OR Apache-2.0 |
| [n0-watcher](https://github.com/n0-computer/n0-watcher) | 1.0.1 | MIT OR Apache-2.0 |
| [ndk-context](https://github.com/rust-windowing/android-ndk-rs) | 0.1.1 | MIT OR Apache-2.0 |
| [netdev](https://github.com/shellrow/netdev) | 0.45.1 | MIT |
| [netdev](https://github.com/shellrow/netdev) | 0.46.3 | MIT |
| [netlink-packet-core](https://github.com/rust-netlink/netlink-packet-core) | 0.8.2 | MIT |
| [netlink-packet-core](https://github.com/rust-netlink/netlink-packet-core) | 0.9.0 | MIT |
| [netlink-packet-route](https://github.com/rust-netlink/netlink-packet-route) | 0.31.0 | MIT |
| [netlink-packet-route](https://github.com/rust-netlink/netlink-packet-route) | 0.33.0 | MIT |
| [netlink-proto](https://github.com/rust-netlink/netlink-proto) | 0.12.2 | MIT |
| [netlink-sys](https://github.com/rust-netlink/netlink-sys) | 0.8.8 | MIT |
| [netlink-sys](https://github.com/rust-netlink/netlink-sys) | 0.9.0 | MIT |
| [netwatch](https://github.com/n0-computer/net-tools) | 0.19.3 | MIT OR Apache-2.0 |
| [nix](https://github.com/nix-rust/nix) | 0.31.3 | MIT |
| [nom](https://github.com/Geal/nom) | 7.1.3 | MIT |
| [noq](https://github.com/n0-computer/noq) | 1.4.0 | MIT OR Apache-2.0 |
| [noq-proto](https://github.com/n0-computer/noq) | 1.4.0 | MIT OR Apache-2.0 |
| [noq-udp](https://github.com/n0-computer/noq) | 1.4.0 | MIT OR Apache-2.0 |
| [nu-ansi-term](https://github.com/nushell/nu-ansi-term) | 0.50.3 | MIT |
| [num-bigint](https://github.com/rust-num/num-bigint) | 0.4.8 | MIT OR Apache-2.0 |
| [num-conv](https://github.com/jhpratt/num-conv) | 0.2.2 | MIT OR Apache-2.0 |
| [num-integer](https://github.com/rust-num/num-integer) | 0.1.47 | MIT OR Apache-2.0 |
| [num-traits](https://github.com/rust-num/num-traits) | 0.2.19 | MIT OR Apache-2.0 |
| [num_enum](https://github.com/illicitonion/num_enum) | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| [num_enum_derive](https://github.com/illicitonion/num_enum) | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| [objc2](https://github.com/madsmtm/objc2) | 0.6.5 | MIT |
| [objc2-core-foundation](https://github.com/madsmtm/objc2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-wlan](https://github.com/madsmtm/objc2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-encode](https://github.com/madsmtm/objc2) | 4.1.0 | MIT |
| [objc2-foundation](https://github.com/madsmtm/objc2) | 0.3.2 | MIT |
| [objc2-security](https://github.com/madsmtm/objc2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-security-foundation](https://github.com/madsmtm/objc2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-system-configuration](https://github.com/madsmtm/objc2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [oid-registry](https://github.com/rusticata/oid-registry.git) | 0.8.1 | MIT OR Apache-2.0 |
| [once_cell](https://github.com/matklad/once_cell) | 1.21.4 | MIT OR Apache-2.0 |
| [once_cell_polyfill](https://github.com/polyfill-rs/once_cell_polyfill) | 1.70.2 | MIT OR Apache-2.0 |
| [opaque-debug](https://github.com/RustCrypto/utils) | 0.3.1 | MIT OR Apache-2.0 |
| [openssl-probe](https://github.com/rustls/openssl-probe) | 0.2.2 | MIT OR Apache-2.0 |
| [papaya](https://github.com/ibraheemdev/papaya) | 0.2.5 | MIT |
| [parking](https://github.com/smol-rs/parking) | 2.2.1 | Apache-2.0 OR MIT |
| [parking_lot](https://github.com/Amanieu/parking_lot) | 0.12.5 | MIT OR Apache-2.0 |
| [parking_lot_core](https://github.com/Amanieu/parking_lot) | 0.9.12 | MIT OR Apache-2.0 |
| [paste](https://github.com/dtolnay/paste) | 1.0.15 | MIT OR Apache-2.0 |
| [pbkdf2](https://github.com/RustCrypto/password-hashes/tree/master/pbkdf2) | 0.12.2 | MIT OR Apache-2.0 |
| [pem](https://github.com/jcreekmore/pem-rs.git) | 3.0.6 | MIT |
| [pem](https://github.com/jcreekmore/pem-rs.git) | 4.0.0 | MIT |
| [pem-rfc7468](https://github.com/RustCrypto/formats) | 1.0.0 | Apache-2.0 OR MIT |
| [percent-encoding](https://github.com/servo/rust-url/) | 2.3.2 | MIT OR Apache-2.0 |
| [pharos](https://github.com/najamelan/pharos) | 0.5.3 | Unlicense |
| [pin-project](https://github.com/taiki-e/pin-project) | 1.1.13 | Apache-2.0 OR MIT |
| [pin-project-internal](https://github.com/taiki-e/pin-project) | 1.1.13 | Apache-2.0 OR MIT |
| [pin-project-lite](https://github.com/taiki-e/pin-project-lite) | 0.2.17 | Apache-2.0 OR MIT |
| [pkcs8](https://github.com/RustCrypto/formats) | 0.11.0 | Apache-2.0 OR MIT |
| [pkg-config](https://github.com/rust-lang/pkg-config-rs) | 0.3.34 | MIT OR Apache-2.0 |
| [plist](https://github.com/ebarnard/rust-plist/) | 1.10.3 | MIT |
| [poly1305](https://github.com/RustCrypto/universal-hashes) | 0.8.0 | Apache-2.0 OR MIT |
| [polyval](https://github.com/RustCrypto/universal-hashes) | 0.6.2 | Apache-2.0 OR MIT |
| [portable-atomic](https://github.com/taiki-e/portable-atomic) | 1.15.0 | Apache-2.0 OR MIT |
| [portmapper](https://github.com/n0-computer/net-tools) | 0.19.3 | MIT OR Apache-2.0 |
| [postcard](https://github.com/jamesmunns/postcard) | 1.1.3 | MIT OR Apache-2.0 |
| [postcard-derive](https://github.com/jamesmunns/postcard) | 0.2.2 | MIT OR Apache-2.0 |
| [potential_utf](https://github.com/unicode-org/icu4x) | 0.1.6 | Unicode-3.0 |
| [powerfmt](https://github.com/jhpratt/powerfmt) | 0.2.0 | MIT OR Apache-2.0 |
| [proc-macro-crate](https://github.com/bkchr/proc-macro-crate) | 3.5.0 | MIT OR Apache-2.0 |
| [proc-macro2](https://github.com/dtolnay/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |
| [qrcode](https://github.com/kennytm/qrcode-rust) | 0.14.1 | MIT OR Apache-2.0 |
| [quick-xml](https://github.com/tafia/quick-xml) | 0.42.0 | MIT |
| [quote](https://github.com/dtolnay/quote) | 1.0.47 | MIT OR Apache-2.0 |
| [r-efi](https://github.com/r-efi/r-efi) | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| [rand](https://github.com/rust-random/rand) | 0.10.3 | MIT OR Apache-2.0 |
| [rand_core](https://github.com/rust-random/rand) | 0.6.4 | MIT OR Apache-2.0 |
| [rand_core](https://github.com/rust-random/rand_core) | 0.10.1 | MIT OR Apache-2.0 |
| [rand_pcg](https://github.com/rust-random/rngs) | 0.10.2 | MIT OR Apache-2.0 |
| [rcgen](https://github.com/rustls/rcgen) | 0.14.10 | MIT OR Apache-2.0 |
| [redox_syscall](https://gitlab.redox-os.org/redox-os/syscall) | 0.5.18 | MIT |
| [regex-automata](https://github.com/rust-lang/regex) | 0.4.18 | MIT OR Apache-2.0 |
| [regex-syntax](https://github.com/rust-lang/regex) | 0.8.11 | MIT OR Apache-2.0 |
| [reloadable-core](https://github.com/MOZGIII/rustls-cert-utils) | 0.1.0 | MIT |
| [reloadable-state](https://github.com/MOZGIII/rustls-cert-utils) | 0.1.0 | MIT |
| [reqwest](https://github.com/seanmonstar/reqwest) | 0.13.5 | MIT OR Apache-2.0 |
| [ring](https://github.com/briansmith/ring) | 0.17.14 | Apache-2.0 AND ISC |
| [ripemd](https://github.com/RustCrypto/hashes) | 0.1.3 | MIT OR Apache-2.0 |
| [ruint](https://github.com/alloy-rs/ruint) | 1.20.1 | MIT |
| [ruint-macro](https://github.com/recmo/uint) | 1.2.1 | MIT |
| [rusqlite](https://github.com/rusqlite/rusqlite) | 0.32.1 | MIT |
| [rustc-hash](https://github.com/rust-lang/rustc-hash) | 2.1.3 | Apache-2.0 OR MIT |
| [rustc_version](https://github.com/djc/rustc-version-rs) | 0.4.1 | MIT OR Apache-2.0 |
| [rusticata-macros](https://github.com/rusticata/rusticata-macros.git) | 4.1.0 | MIT/Apache-2.0 |
| [rustls](https://github.com/rustls/rustls) | 0.23.46 | Apache-2.0 OR ISC OR MIT |
| [rustls-cert-file-reader](https://github.com/MOZGIII/rustls-cert-utils) | 0.4.2 | MIT |
| [rustls-cert-read](https://github.com/MOZGIII/rustls-cert-utils) | 0.3.0 | MIT |
| [rustls-cert-reloadable-resolver](https://github.com/MOZGIII/rustls-cert-utils) | 0.7.1 | MIT |
| [rustls-native-certs](https://github.com/rustls/rustls-native-certs) | 0.8.5 | Apache-2.0 OR ISC OR MIT |
| [rustls-pki-types](https://github.com/rustls/pki-types) | 1.15.1 | MIT OR Apache-2.0 |
| [rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) | 0.7.1 | MIT OR Apache-2.0 |
| [rustls-platform-verifier-android](https://github.com/rustls/rustls-platform-verifier) | 0.2.0 | MIT OR Apache-2.0 |
| [rustls-webpki](https://github.com/rustls/webpki) | 0.103.15 | ISC |
| [rustversion](https://github.com/dtolnay/rustversion) | 1.0.23 | MIT OR Apache-2.0 |
| [ryu](https://github.com/dtolnay/ryu) | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| [salsa20](https://github.com/RustCrypto/stream-ciphers) | 0.10.2 | MIT OR Apache-2.0 |
| [same-file](https://github.com/BurntSushi/same-file) | 1.0.6 | Unlicense/MIT |
| [schannel](https://github.com/steffengy/schannel-rs) | 0.1.30 | MIT |
| [scoped-tls](https://github.com/alexcrichton/scoped-tls) | 1.0.1 | MIT/Apache-2.0 |
| [scopeguard](https://github.com/bluss/scopeguard) | 1.2.0 | MIT OR Apache-2.0 |
| [scrypt](https://github.com/RustCrypto/password-hashes/tree/master/scrypt) | 0.11.0 | MIT OR Apache-2.0 |
| [secp256k1](https://github.com/rust-bitcoin/rust-secp256k1/) | 0.29.1 | CC0-1.0 |
| [secp256k1-sys](https://github.com/rust-bitcoin/rust-secp256k1/) | 0.10.1 | CC0-1.0 |
| [security-framework](https://github.com/kornelski/rust-security-framework) | 3.7.0 | MIT OR Apache-2.0 |
| [security-framework-sys](https://github.com/kornelski/rust-security-framework) | 2.17.0 | MIT OR Apache-2.0 |
| [seize](https://github.com/ibraheemdev/seize) | 0.5.1 | MIT |
| [semver](https://github.com/dtolnay/semver) | 1.0.28 | MIT OR Apache-2.0 |
| [send_wrapper](https://github.com/thk1/send_wrapper) | 0.6.0 | MIT/Apache-2.0 |
| [serde](https://github.com/serde-rs/serde) | 1.0.229 | MIT OR Apache-2.0 |
| [serde_bytes](https://github.com/serde-rs/bytes) | 0.11.19 | MIT OR Apache-2.0 |
| [serde_core](https://github.com/serde-rs/serde) | 1.0.229 | MIT OR Apache-2.0 |
| [serde_derive](https://github.com/serde-rs/serde) | 1.0.229 | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | 1.0.151 | MIT OR Apache-2.0 |
| [serde_spanned](https://github.com/toml-rs/toml) | 1.1.2 | MIT OR Apache-2.0 |
| [serdect](https://github.com/RustCrypto/formats) | 0.4.3 | Apache-2.0 OR MIT |
| [sha1](https://github.com/RustCrypto/hashes) | 0.11.0 | MIT OR Apache-2.0 |
| [sha1_smol](https://github.com/mitsuhiko/sha1-smol) | 1.0.1 | BSD-3-Clause |
| [sha2](https://github.com/RustCrypto/hashes) | 0.10.9 | MIT OR Apache-2.0 |
| [sha2](https://github.com/RustCrypto/hashes) | 0.11.1 | MIT OR Apache-2.0 |
| [sharded-slab](https://github.com/hawkw/sharded-slab) | 0.1.7 | MIT |
| [shlex](https://github.com/comex/rust-shlex) | 2.0.1 | MIT OR Apache-2.0 |
| [signal-hook-registry](https://github.com/vorner/signal-hook) | 1.4.8 | MIT OR Apache-2.0 |
| [signature](https://github.com/RustCrypto/traits/tree/master/signature) | 2.2.0 | Apache-2.0 OR MIT |
| [signature](https://github.com/RustCrypto/traits) | 3.0.0 | Apache-2.0 OR MIT |
| [simd-adler32](https://github.com/mcountryman/simd-adler32) | 0.3.10 | MIT |
| [simd_cesu8](https://github.com/seancroach/simd_cesu8) | 1.2.0 | Apache-2.0 OR MIT |
| [simdutf8](https://github.com/rusticstuff/simdutf8) | 0.1.5 | MIT OR Apache-2.0 |
| [simple-dns](https://github.com/balliegojr/simple-dns) | 0.12.0 | MIT |
| [slab](https://github.com/tokio-rs/slab) | 0.4.12 | MIT |
| [slotmap](https://github.com/orlp/slotmap) | 1.1.1 | Zlib |
| [smallvec](https://github.com/servo/rust-smallvec) | 1.16.2 | MIT OR Apache-2.0 |
| [socket2](https://github.com/rust-lang/socket2) | 0.6.5 | MIT OR Apache-2.0 |
| [sorted-index-buffer](https://github.com/n0-computer/iroh) | 0.2.1 | MIT OR Apache-2.0 |
| [spez](https://github.com/m-ou-se/spez) | 0.1.2 | BSD-2-Clause |
| [spin](https://github.com/mvdnes/spin-rs.git) | 0.10.1 | MIT |
| [spki](https://github.com/RustCrypto/formats) | 0.8.1 | Apache-2.0 OR MIT |
| [stable_deref_trait](https://github.com/storyyeller/stable_deref_trait) | 1.2.1 | MIT OR Apache-2.0 |
| [strsim](https://github.com/rapidfuzz/strsim-rs) | 0.11.1 | MIT |
| [strum](https://github.com/Peternator7/strum) | 0.28.0 | MIT |
| [strum_macros](https://github.com/Peternator7/strum) | 0.28.0 | MIT |
| [subtle](https://github.com/dalek-cryptography/subtle) | 2.6.1 | BSD-3-Clause |
| [syn](https://github.com/dtolnay/syn) | 2.0.119 | MIT OR Apache-2.0 |
| [syn](https://github.com/dtolnay/syn) | 3.0.6 | MIT OR Apache-2.0 |
| [sync_wrapper](https://github.com/Actyx/sync_wrapper) | 1.0.2 | Apache-2.0 |
| [synstructure](https://github.com/mystor/synstructure) | 0.13.2 | MIT |
| [synstructure](https://github.com/mystor/synstructure) | 0.14.0 | MIT |
| [system-configuration](https://github.com/mullvad/system-configuration-rs) | 0.8.0 | MIT OR Apache-2.0 |
| [system-configuration-sys](https://github.com/mullvad/system-configuration-rs) | 0.6.0 | MIT OR Apache-2.0 |
| [thiserror](https://github.com/dtolnay/thiserror) | 1.0.69 | MIT OR Apache-2.0 |
| [thiserror](https://github.com/dtolnay/thiserror) | 2.0.21 | MIT OR Apache-2.0 |
| [thiserror-impl](https://github.com/dtolnay/thiserror) | 1.0.69 | MIT OR Apache-2.0 |
| [thiserror-impl](https://github.com/dtolnay/thiserror) | 2.0.21 | MIT OR Apache-2.0 |
| [thread_local](https://github.com/Amanieu/thread_local-rs) | 1.1.10 | MIT OR Apache-2.0 |
| [time](https://github.com/time-rs/time) | 0.3.55 | MIT OR Apache-2.0 |
| [time-core](https://github.com/time-rs/time) | 0.1.9 | MIT OR Apache-2.0 |
| [time-macros](https://github.com/time-rs/time) | 0.2.32 | MIT OR Apache-2.0 |
| [tinystr](https://github.com/unicode-org/icu4x) | 0.8.4 | Unicode-3.0 |
| [tinyvec](https://github.com/Lokathor/tinyvec) | 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| [tokio](https://github.com/tokio-rs/tokio) | 1.54.1 | MIT |
| [tokio-macros](https://github.com/tokio-rs/tokio) | 2.7.2 | MIT |
| [tokio-rustls](https://github.com/rustls/tokio-rustls) | 0.26.6 | MIT OR Apache-2.0 |
| [tokio-rustls-acme](https://github.com/n0-computer/tokio-rustls-acme) | 0.9.1 | Apache-2.0 OR MIT |
| [tokio-stream](https://github.com/tokio-rs/tokio) | 0.1.19 | MIT |
| [tokio-util](https://github.com/tokio-rs/tokio) | 0.7.20 | MIT |
| [tokio-websockets](https://github.com/Gelbpunkt/tokio-websockets/) | 0.13.3 | MIT |
| [toml](https://github.com/toml-rs/toml) | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_datetime](https://github.com/toml-rs/toml) | 1.1.1+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_edit](https://github.com/toml-rs/toml) | 0.25.13+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_parser](https://github.com/toml-rs/toml) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_writer](https://github.com/toml-rs/toml) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [tower](https://github.com/tower-rs/tower) | 0.5.3 | MIT |
| [tower-http](https://github.com/tower-rs/tower-http) | 0.6.11 | MIT |
| [tower-layer](https://github.com/tower-rs/tower) | 0.3.3 | MIT |
| [tower-service](https://github.com/tower-rs/tower) | 0.3.3 | MIT |
| [tracing](https://github.com/tokio-rs/tracing) | 0.1.44 | MIT |
| [tracing-attributes](https://github.com/tokio-rs/tracing) | 0.1.31 | MIT |
| [tracing-core](https://github.com/tokio-rs/tracing) | 0.1.36 | MIT |
| [tracing-log](https://github.com/tokio-rs/tracing) | 0.2.0 | MIT |
| [tracing-subscriber](https://github.com/tokio-rs/tracing) | 0.3.23 | MIT |
| [try-lock](https://github.com/seanmonstar/try-lock) | 0.2.5 | MIT |
| [typenum](https://github.com/paholg/typenum) | 1.20.1 | MIT OR Apache-2.0 |
| [unicode-ident](https://github.com/dtolnay/unicode-ident) | 1.0.26 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-segmentation](https://github.com/unicode-rs/unicode-segmentation) | 1.13.3 | MIT OR Apache-2.0 |
| [unicode-xid](https://github.com/unicode-rs/unicode-xid) | 0.2.6 | MIT OR Apache-2.0 |
| [universal-hash](https://github.com/RustCrypto/traits) | 0.5.1 | MIT OR Apache-2.0 |
| [untrusted](https://github.com/briansmith/untrusted) | 0.9.0 | ISC |
| [ureq](https://github.com/algesten/ureq) | 2.12.1, vendored with a patch (`vendor/ureq`) | MIT OR Apache-2.0 |
| [url](https://github.com/servo/rust-url) | 2.5.8 | MIT OR Apache-2.0 |
| [utf8_iter](https://github.com/hsivonen/utf8_iter) | 1.0.4 | Apache-2.0 OR MIT |
| [utf8parse](https://github.com/alacritty/vte) | 0.2.2 | Apache-2.0 OR MIT |
| [vcpkg](https://github.com/mcgoo/vcpkg-rs) | 0.2.15 | MIT/Apache-2.0 |
| [version_check](https://github.com/SergioBenitez/version_check) | 0.9.5 | MIT/Apache-2.0 |
| [walkdir](https://github.com/BurntSushi/walkdir) | 2.5.0 | Unlicense/MIT |
| [want](https://github.com/seanmonstar/want) | 0.3.2 | MIT |
| [wasi](https://github.com/bytecodealliance/wasi) | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) | 0.2.128 | MIT OR Apache-2.0 |
| [wasm-bindgen-futures](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures) | 0.4.78 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro) | 0.2.128 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro-support](https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support) | 0.2.128 | MIT OR Apache-2.0 |
| [wasm-bindgen-shared](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared) | 0.2.128 | MIT OR Apache-2.0 |
| [wasm-streams](https://github.com/MattiasBuelens/wasm-streams/) | 0.5.0 | MIT OR Apache-2.0 |
| [web-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys) | 0.3.105 | MIT OR Apache-2.0 |
| [web-time](https://github.com/daxpedda/web-time) | 1.1.0 | MIT OR Apache-2.0 |
| [webpki-root-certs](https://github.com/rustls/webpki-roots) | 1.0.11 | CDLA-Permissive-2.0 |
| [webpki-roots](https://github.com/rustls/webpki-roots) | 0.26.11 | CDLA-Permissive-2.0 |
| [webpki-roots](https://github.com/rustls/webpki-roots) | 1.0.9 | CDLA-Permissive-2.0 |
| [widestring](https://github.com/VoidStarKat/widestring-rs) | 1.2.1 | MIT OR Apache-2.0 |
| [winapi](https://github.com/retep998/winapi-rs) | 0.3.9 | MIT/Apache-2.0 |
| [winapi-i686-pc-windows-gnu](https://github.com/retep998/winapi-rs) | 0.4.0 | MIT/Apache-2.0 |
| [winapi-util](https://github.com/BurntSushi/winapi-util) | 0.1.11 | Unlicense OR MIT |
| [winapi-x86_64-pc-windows-gnu](https://github.com/retep998/winapi-rs) | 0.4.0 | MIT/Apache-2.0 |
| [windows](https://github.com/microsoft/windows-rs) | 0.62.2 | MIT OR Apache-2.0 |
| [windows-collections](https://github.com/microsoft/windows-rs) | 0.3.2 | MIT OR Apache-2.0 |
| [windows-core](https://github.com/microsoft/windows-rs) | 0.62.2 | MIT OR Apache-2.0 |
| [windows-future](https://github.com/microsoft/windows-rs) | 0.3.2 | MIT OR Apache-2.0 |
| [windows-implement](https://github.com/microsoft/windows-rs) | 0.60.2 | MIT OR Apache-2.0 |
| [windows-interface](https://github.com/microsoft/windows-rs) | 0.59.3 | MIT OR Apache-2.0 |
| [windows-link](https://github.com/microsoft/windows-rs) | 0.2.1 | MIT OR Apache-2.0 |
| [windows-numerics](https://github.com/microsoft/windows-rs) | 0.3.1 | MIT OR Apache-2.0 |
| [windows-registry](https://github.com/microsoft/windows-rs) | 0.6.1 | MIT OR Apache-2.0 |
| [windows-result](https://github.com/microsoft/windows-rs) | 0.4.1 | MIT OR Apache-2.0 |
| [windows-strings](https://github.com/microsoft/windows-rs) | 0.5.1 | MIT OR Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) | 0.45.0 | MIT OR Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) | 0.52.0 | MIT OR Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) | 0.61.2 | MIT OR Apache-2.0 |
| [windows-targets](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows-targets](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows-threading](https://github.com/microsoft/windows-rs) | 0.2.1 | MIT OR Apache-2.0 |
| [windows_aarch64_gnullvm](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_aarch64_gnullvm](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_aarch64_msvc](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_aarch64_msvc](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_i686_gnu](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_i686_gnu](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_i686_gnullvm](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_i686_msvc](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_i686_msvc](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_x86_64_gnu](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_gnu](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_x86_64_gnullvm](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_gnullvm](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [windows_x86_64_msvc](https://github.com/microsoft/windows-rs) | 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_msvc](https://github.com/microsoft/windows-rs) | 0.52.6 | MIT OR Apache-2.0 |
| [winnow](https://github.com/winnow-rs/winnow) | 1.0.4 | MIT |
| [wmi](https://github.com/ohadravid/wmi-rs) | 0.18.4 | MIT OR Apache-2.0 |
| [writeable](https://github.com/unicode-org/icu4x) | 0.6.4 | Unicode-3.0 |
| [ws_stream_wasm](https://github.com/najamelan/ws_stream_wasm) | 0.7.5 | Unlicense |
| [x25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek/tree/main/x25519-dalek) | 2.0.1 | BSD-3-Clause |
| [x509-parser](https://github.com/rusticata/x509-parser.git) | 0.18.1 | MIT OR Apache-2.0 |
| [xml-rs](https://github.com/kornelski/xml-rs) | 0.8.29 | MIT |
| [xmltree](https://github.com/eminence/xmltree-rs) | 0.10.3 | MIT |
| [yasna](https://github.com/qnighy/yasna.rs) | 0.6.0 | MIT OR Apache-2.0 |
| [yoke](https://github.com/unicode-org/icu4x) | 0.8.3 | Unicode-3.0 |
| [yoke-derive](https://github.com/unicode-org/icu4x) | 0.8.3 | Unicode-3.0 |
| [zerocopy](https://github.com/google/zerocopy) | 0.8.59 | BSD-2-Clause OR Apache-2.0 OR MIT |
| [zerocopy-derive](https://github.com/google/zerocopy) | 0.8.59 | BSD-2-Clause OR Apache-2.0 OR MIT |
| [zerofrom](https://github.com/unicode-org/icu4x) | 0.1.8 | Unicode-3.0 |
| [zerofrom-derive](https://github.com/unicode-org/icu4x) | 0.1.8 | Unicode-3.0 |
| [zeroize](https://github.com/RustCrypto/utils) | 1.9.0 | Apache-2.0 OR MIT |
| [zeroize_derive](https://github.com/RustCrypto/utils) | 1.5.0 | Apache-2.0 OR MIT |
| [zerotrie](https://github.com/unicode-org/icu4x) | 0.2.5 | Unicode-3.0 |
| [zerovec](https://github.com/unicode-org/icu4x) | 0.11.8 | Unicode-3.0 |
| [zerovec-derive](https://github.com/unicode-org/icu4x) | 0.11.6 | Unicode-3.0 |
| [zmij](https://github.com/dtolnay/zmij) | 1.0.23 | MIT |

## StartOS package build tools

`packaging/startos/xbt-agent-wallet` is built with Start9's `@start9labs/start-sdk` (MIT,
Copyright (c) 2023 Start9 Labs, Inc.; now in <https://github.com/Start9Labs/start-technologies>). Its `Makefile` includes the SDK's `s9pk.mk`. These npm
packages are used to build the package and are not included in this repository:

| package | version | licence |
|---|---|---|
| @iarna/toml | 3.0.0 | ISC |
| @noble/curves | 1.9.7 | MIT |
| @noble/hashes | 1.8.0 | MIT |
| @nodable/entities | 2.2.0 | MIT |
| @start9labs/start-sdk | 2.0.9 | MIT |
| @types/ini | 4.1.1 | MIT |
| @types/node | 22.20.4 | MIT |
| @vercel/ncc | 0.38.4 | MIT |
| anynum | 1.0.1 | MIT |
| deep-equality-data-structures | 2.0.0 | MIT |
| fast-xml-builder | 1.3.1 | MIT |
| fast-xml-parser | 5.7.3 | MIT |
| ini | 5.0.0 | ISC |
| isomorphic-fetch | 3.0.0 | MIT |
| mime | 4.1.0 | MIT |
| node-fetch | 2.7.0 | MIT |
| object-hash | 3.0.0 | MIT |
| path-expression-matcher | 1.6.2 | MIT |
| prettier | 3.9.9 | MIT |
| strnum | 2.4.2 | MIT |
| tr46 | 0.0.3 | MIT |
| typescript | 6.0.3 | Apache-2.0 |
| undici-types | 6.21.0 | MIT |
| webidl-conversions | 3.0.1 | BSD-2-Clause |
| whatwg-fetch | 3.6.20 | MIT |
| whatwg-url | 5.0.0 | MIT |
| xml-naming | 0.3.0 | MIT |
| yaml | 2.9.1 | ISC |
| zod | 4.4.3 | MIT |
| zod-deep-partial | 1.4.4 | MIT |

## Standards and prior work

These are not code in this repository, but the design depends on them, and the credit is theirs.
`docs/REFERENCES.md` gives a reference for each and for the prior art of the designs (stream
tickets, the lottery, the sealed draw).

* **Payment channels.** The on-chain channel this project had until October 2026 was a one-way
  channel in the style of Jeremy Spilman's proposal to the bitcoin-development list (20 April
  2013), in the `CHECKLOCKTIMEVERIFY` form of BIP 65. Its code is no longer in this tree (it is
  in the git history); the credit stays with the history of the project.
* **x402** (<https://github.com/x402-foundation/x402>, Apache-2.0), the HTTP 402 payment protocol
  created by Coinbase and kept since April 2026 by the x402 Foundation. The ticket, lottery and
  pay-with-work entries of a 402 use its message shapes with schemes of our own, which upstream
  does not define. (The removed on-chain channel was carried under the name of its
  `batch-settlement` scheme.)
* **Model Context Protocol** (<https://modelcontextprotocol.io>), the protocol the wallet's MCP
  server speaks.
* **Bitcoin Knots** (<https://github.com/bitcoinknots/bitcoin>, maintained by Luke Dashjr): the
  BLAKE2b proof of work (Luke Dashjr), the unified opt-in signature hash that protects against
  replay (Kyle Santiago), and the consensus rules this code follows. What was ported or copied
  is listed under "Included in this repository".
* **Bitcoin Improvement Proposals:** BIP32, BIP39, BIP65, BIP66, BIP86, BIP110, BIP122, BIP125,
  BIP143, BIP144, BIP173, BIP340, BIP341 and BIP350.
* **RFCs:** RFC 6979 (deterministic ECDSA), RFC 8032 (Ed25519), RFC 4648 (base encodings), RFC 8259 (JSON).
* **ECDSA adaptor signatures** with a DLEQ proof (the retired hub; the code is in the git
  history): Andrew Poelstra's scriptless scripts, and Lloyd Fournier's "One-Time Verifiably
  Encrypted Signatures A.K.A. Adaptor Signatures", which libsecp256k1-zkp's `ecdsa_adaptor`
  module (<https://github.com/BlockstreamResearch/secp256k1-zkp>) implements.
* **Lightning:** BOLT 11 invoices and BOLT 12 offers (<https://github.com/lightning/bolts>), and
  lnd's macaroon and REST formats (<https://github.com/lightningnetwork/lnd>, Lightning Labs,
  MIT) as used by Lightning Fork (<https://github.com/paulscode/lightning-fork>, Paul Lamb, MIT),
  which the Lightning rail pays through. Hold invoices, which stream tickets are made of, are
  lnd's (Joost Jager, 2019).
* **Pay with work:** DATUM and TIDES (OCEAN; DATUM Gateway is MIT, Copyright (c) 2024-2025
  Bitcoin Ocean, LLC, Jason Hughes, and individual contributors), the mining and payout schemes
  the `xbt-work` receipts and coinbase audit are built around. No DATUM code is in this tree.
* **Packaging:** umbrelOS (<https://github.com/getumbrel/umbrel>) and StartOS
  (<https://github.com/Start9Labs/start-technologies>) app formats. The app files under
  `packaging/` were written for this project and follow those formats. umbrelOS itself is under
  the PolyForm Noncommercial License 1.0.0, which is not an open-source licence, and its app
  repository carries no licence file; we know of no file here that is copied from either.
