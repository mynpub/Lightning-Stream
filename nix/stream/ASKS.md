# Asks for the Stream team: what in the app would remove the remaining manual steps

From HANDS-OFF.md (the node image, an owner with no terminal). Most important first. None of these is
made here; the module works without them.

1. **Publish and pin a release that has Add money and the open key.** `packaging/images.lock` pins
   0.2.19 (2026-11-09). The Add money page (`crates/xbt-wallet-ui/src/app.rs`, `add_money_page`,
   2026-11-10), the open key made by `node-keys` on a new install (`crates/xbt-wallet-ui/src/node_keys.rs`,
   2026-11-10) and "Open your connection" (2026-11-11) are newer. Without them the first channel needs
   `lncli` in a terminal. Then run `packaging/pin_images.py`; the module reads the pins from there.

2. **A login by a secret the proxy holds, for one login.** `XBT_UI_PLATFORM_LOGIN` trusts a peer
   address; on Linux every service uses the host's network, so that peer would be every program on the
   box, and the module does not use it. A setting such as `XBT_UI_PROXY_LOGIN_TOKEN_FILE`: a request that
   carries `X-XBT-Proxy-Login: <the file's secret>` is the owner's, already logged in by the box; the
   file is root-only and the proxy (this module's nginx) gets it as a systemd credential. No local
   program can forge it without root. Where: `crates/xbt-wallet-ui/src/auth.rs` (beside
   `PlatformLogin`), `config.rs` (the setting), `app.rs` (where `platform_owner` is checked). With it,
   the Start here page and the second password go away.

3. **A first-run page that walks through the whole setup in order**, one step per screen, each with a
   "Done" state: password (skipped behind a proxy login), PIN (offered first, the browser key under
   "Advanced"), safe starter rules, real money, Add money, open the connection, allow the suggested
   shop. Today these are on Setup, Settings and Add money separately. Where: `crates/xbt-wallet-ui/src/setup.rs`
   and the Home page in `app.rs`.

4. **The PIN as the default approval for a box with no terminal**, and a PIN reset the owner can reach.
   The PIN page says "Reset it from the box's own page (the app's Reset PIN action)": that action exists
   on StartOS, not on Linux. A setting naming where the reset is (`XBT_UI_PIN_RESET_HINT`), or a reset
   behind the platform login. Where: `app.rs` (`pin_section`), `prefs.rs` (the simple view as default).

5. **Download a backup.** One button (Settings) that downloads the channel proofs
   (`ln_funding.json`), the rules and the keys the app can export, sealed with the approval key or the
   PIN, and an "Upload a backup" on a new box. Today a lost disk means every channel must be closed and
   opened again (docs/LIMITS.md, lines 1351-1360). Where: a new `crates/xbt-wallet-ui/src/backup.rs`,
   with the signer's side in `crates/xbt-signer/src/ln_funding.rs` (`Kept`).

6. **Restart itself after a change that needs a restart.** The app says "a signed change waits for a
   restart" and shows `XBT_UI_RESTART_HINT`. The containers already run under `xbt-supervise`, which
   restarts on a watched file: watching the file such a change writes would remove the step. Where: the
   services' `--watch` lists in `packaging/linux/docker-compose.yml`, and whatever `app.rs` writes.

7. **"Your connection is opening" on Home**, with the time to expect (confirmations, then minutes), so
   the owner does not think it failed. Where: `app.rs`, Home, from `funding_status`.

8. **Seller pages through the same port.** A seller's own page opens on ports 33521-33524, which stay
   on loopback here; the module turns the feature off (`XBT_UI_APP_PORTS=""`). Serving them under a
   path of the UI's own origin (or the proxy telling the app which ports it forwards) would bring it
   back. Where: `crates/xbt-wallet-ui/src/seller_app.rs`.

9. **"Write down your Lightning words" as a setup step**, when the platform says where the words are
   shown (`XBT_UI_SEED_URL=/_box/seed`), with a tick "I have written them down". Where: `setup.rs`.
