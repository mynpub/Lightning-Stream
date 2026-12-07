# Lightning Stream on NixOS (datum-node-image plugin)

`module.nix` adds `services.lightning-stream`: Lightning Stream beside the image's XBT node (Knots,
BLAKE2b) and a Lightning Fork node. It runs the project's own `packaging/linux/docker-compose.yml`
with the images pinned there by digest, the same programs as on Umbrel and plain Linux.

## What turning it on does

```nix
services.lightning-stream.enable = true;
```

- Turns on Docker.
- Makes a login password for the app and an RPC login for the node, once, in
  `/var/lib/lightning-stream/secrets/` (0700). The node gets an `rpcauth` line for it; the image's
  node config includes it. Nothing secret goes into the Nix store.
- Writes `/var/lib/lightning-stream/.env` (0600) from the options at every start.
- Pulls the pinned images (needs internet on the first boot) and starts the app.
- When the Lightning node's `admin.macaroon` exists and the node answers, has the node make the app's
  narrow macaroons from it (the paying key, and on a new install the key that opens the first
  channel). The admin macaroon is read once and never copied.
- **Opens one port, 8443: the app's page in the browser**, at `https://<the box>:8443/`, with the
  setup page's own certificate. Only a browser logged in to the setup page gets past it (see below).

Defaults: every port of the app on 127.0.0.1; the app's own Stream Gateway (stratum 23339, API 7153),
not the image's gateway on 23334; the hashmaker, the Stream relay and the VPN off.

## How the browser page works (`web`, on when the image's setup page is)

`lightning-stream-web` is a small nginx from nixpkgs, under its own throwaway user, on port 8443:

1. **The setup page's login, reused.** The setup page's session cookie is not tied to a port, so the
   browser sends it to 8443 too. For each request nginx asks the setup page
   (`https://127.0.0.1:443/api/update-status`, a page that needs its login) whether that session is
   valid, and lets the request through only on a yes. The answer is kept 30 s per session, in memory.
   No session, or a wrong one: a page that says "Log in to your box first", with a link to the setup
   page. The app is never reached.
2. **The app's own login stays.** The app behind it still asks for its password; nothing in the app
   is switched off (no trusted header: the Linux package has none, and `XBT_UI_PLATFORM_LOGIN` trusts a
   peer address, which here would be every program on the box). When the browser asks for the app's
   login page, nginx shows a "Start here" page first (`/_box/start`, behind the same check) with the
   app's password and a Copy button. The browser can remember it.
3. **The Lightning wallet's 24 words** (made by `nix/lightning-fork`) are on `/_box/seed`, behind the
   same check, so the owner can write them down without a terminal (`web.seedFile = null` turns this off).
4. The certificate, its key and the app's password reach nginx as systemd credentials (in memory, for
   this unit only); the words are copied into its private `/run` folder. The setup page's cookies are
   removed before a request reaches the app; the app gets only its own (`xbtui`).

One login would need the image's help: IMAGE-ASKS.md. The owner's whole path: HANDS-OFF.md.

## What to do next

Open `https://<the box>:8443/` in the browser you set the box up with, and follow HANDS-OFF.md.
Without the setup page (another NixOS host), use an SSH tunnel to 127.0.0.1:8482 and the password in
`/var/lib/lightning-stream/secrets/ui-password`.

Back up `/var/lib/lightning-stream/data` (keys, rules, tickets, channel proofs). Restart: `sudo
systemctl restart lightning-stream`. Logs: `sudo docker logs lightning-stream-ui-1` (or `-signer-1`,
`-datum-1`); the page: `journalctl -u lightning-stream-web`.

## Options you may want

| option | default | |
|---|---|---|
| `lightning.tlsCert` | `/var/lib/lightning-fork/tls.cert` | must be readable by others (0644) |
| `lightning.adminMacaroon` | `…/data/chain/bitcoin/mainnet/admin.macaroon` | `null`: paste narrow macaroons in the app instead |
| `ui.passwordFile` | made at first boot | shown on the Start here page |
| `web.enable` | on with the setup page | `web.port` 8443, `web.openFirewall` true, `web.seedFile` the wallet's words |
| `gateway.mode` | `bundled` | `own` points rentals at your DATUM gateway; a stock one (the image's) has unmasked jobs, so every rental is refused |
| `hashmaker.enable` | off | needs miners on a LAN; a VPS has none |
| `relay.enable` | off | takes public 443, which the image's setup page holds: refused |
| `extraSettings` | `{}` | more `.env` keys, such as `LS_AI_BIND` (no secrets) |

## Testing (maintainers)

`test.nix` is an offline NixOS test of the first-boot step (secrets, `.env`, `rpcauth`); it cannot pull
images, so it stops there. `web-check.sh <datum-node-image checkout>` runs the browser page's nginx
config as built by the module, without a VM, between a stand-in setup page and a stand-in app, and
checks the gate (passed on the build VM, 2026-12-07). The full test is manual, on a QEMU guest of the image built with
`datum-node-image/flake.nix` (`--override-input lightning-stream path:$PWD` before a push):

1. Boot the qcow2 with 4 GB RAM, 40 GB disk, user networking with `hostfwd=tcp::2222-:22`.
2. `systemctl status lightning-stream-rpcauth bitcoind-blake2b`: both active. The app's login works:
   `sudo -u bitcoind-blake2b bitcoin-cli -datadir=/var/lib/bitcoind-blake2b -rpcuser=lightning-stream -rpcpassword="$(sudo cat /var/lib/lightning-stream/secrets/node-rpc-password)" getblockcount`.
3. Without a Lightning node: `journalctl -u lightning-stream` says "no Lightning node certificate"
   and retries each minute.
4. With Lightning Fork running and its wallet unlocked: `lightning-stream` becomes active, `docker ps`
   shows init exited 0 and witness, signer, mcp, ui, connector, gateway, datum, hashtaker up;
   `ss -ltnp` shows every app port on 127.0.0.1 only and nginx on 8443; `lightning-stream-node-keys` active and
   `/var/lib/lightning-stream/data/run/ln/rail.macaroon` present.
5. Browser to `https://<guest>:8443/` (forward it): without the setup page's login, "Log in to your
   box first"; after it, GET `/login` shows the Start here page with the password; log in; Settings →
   Your node shows the node connected. Log out of the setup page: within 30 s 8443 refuses again.
6. `nix store` grep for both passwords finds nothing; `stat -c %a .env` is 600.
7. Reboot: everything comes back without the node-keys step running again.
