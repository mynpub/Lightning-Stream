# Lightning Stream on the node image: the owner's path, step by step

From "Lightning Stream is switched on" to "I bought something from a shop", for an owner who has never
opened a terminal. Each step is marked:

- **AUTO**: the box does it, nobody clicks.
- **CLICK**: one click (or one short form) in the browser.
- **OWNER**: only the owner can do it, and why.
- **NOT YET**: needs a terminal today; the fix is named (ASKS.md for the app, IMAGE-ASKS.md for the image).

Quoted text is what the owner should see on the screen, word for word. Text that the app shows today
is marked (app); text this module shows is marked (module); text that does not exist yet is marked (ask).

## 0. Before: the box itself

The owner has already used the image's setup page: opened `https://<the box>/`, typed the setup code,
chose a box password, pasted a payout address. Nothing here changes that.

## 1. The box starts Lightning Stream

| # | step | who | notes |
|---|---|---|---|
| 1.1 | Docker on, app password made, node RPC login made, `.env` written | AUTO | `lightning-stream-ui-password`, `lightning-stream-rpcauth`, `lightning-stream` |
| 1.2 | The app's pinned images downloaded and started | AUTO | needs internet; retried every minute |
| 1.3 | The XBT node catches up with the chain | AUTO | the image's fast start; hours |
| 1.4 | The Lightning wallet made and unlocked, its 24 words saved in a root-only file | AUTO | `nix/lightning-fork` (another module) |
| 1.5 | The app's Lightning keys baked from the node's admin key, read once | AUTO | `lightning-stream-node-keys`, as soon as the wallet answers |
| 1.6 | The app's page served at `https://<the box>:8443/`, the only port opened | AUTO | `lightning-stream-web` |

Nothing for the owner to do in this part. It can take hours on the first day (the node's sync), which
the owner cannot see yet: see IMAGE-ASKS.md, "a Plugins card".

## 2. Reaching the app

| # | step | who | what the owner sees |
|---|---|---|---|
| 2.1 | Learn the address `https://<the box>:8443/` | OWNER, today | Nothing on the box tells them yet. Until the image links to it (IMAGE-ASKS.md), the instructions that come with the image must say: "Lightning Stream is at the same address as your setup page, with **:8443** after it, for example https://203.0.113.7:8443/." |
| 2.2 | The browser's certificate warning | CLICK (maybe) | The same certificate as the setup page. Chrome usually remembers the owner's earlier "Proceed"; Firefox asks once more for the new port: "Advanced, then Accept the Risk and Continue", as on the setup page. (Not tested in a browser.) |
| 2.3 | Logged in to the setup page? | AUTO | If not (module): "**Log in to your box first.** Lightning Stream opens only for the person logged in to the setup page of this box." with a button "Open the setup page and log in", then "I have logged in, try again". |

Why this is safe: the port lets nothing through to the app unless the browser holds a valid session of
the setup page (checked with the setup page itself on every request, the answer kept for 30 seconds).
The app's own password still guards the app behind it.

## 3. The login

| # | step | who | what the owner sees |
|---|---|---|---|
| 3.1 | The "Start here" page with the app's password | AUTO | (module) "You are logged in to your box. Lightning Stream has a password of its own, made for you when it was installed:" then the password, a **Copy the password** button, and "Press the button below, paste the password and press Log in. Your browser can remember it for next time." |
| 3.2 | Log in to the app | CLICK | (module) button **Open Lightning Stream**, then the app's login: paste, **Log in**. |

Two logins remain (the box's, then the app's). One login needs either the image (IMAGE-ASKS.md, single
sign-on) or the app (ASKS.md, a login by a secret the proxy holds).

## 4. The Lightning wallet's 24 words

| # | step | who | what the owner sees |
|---|---|---|---|
| 4.1 | Show the words | CLICK | (module) on Start here: "Your box made a Lightning wallet for you. Write its 24 words on paper before you put money in it: **show my 24 words**." |
| 4.2 | Write them on paper | OWNER | Must be the owner's hand and paper: a copy on the box does not survive the box. (module) "**Anyone who sees these words can take the money in your Lightning wallet.** Write them on paper, in order, and keep the paper somewhere safe. Do not take a photo of them, and never type them into a website, a chat or an email. Nobody, not us, not support, will ever ask for them." |
| 4.3 | Remove the words from the box after writing them down | NOT YET | (ask) "I have written them down: remove them from this box". Needs a small action behind the login (ASKS.md / the Lightning module). |
| 4.4 | Back up the channels (`channel.backup` of the Lightning node) | NOT YET | The words bring back coins in the wallet, not coins inside an open channel. The page says so. Needs a download (ASKS.md). |

## 5. The approval key

| # | step | who | what the owner sees |
|---|---|---|---|
| 5.1 | Make the approval key, or choose a PIN | OWNER | It must be made where the owner is: a key in the browser, or a PIN only the owner knows. The box cannot choose it, or the box alone could approve spending. (app) the setup page asks for it first; the PIN form says "Instead of a key in this browser, choose a PIN: the box keeps the approval key, sealed, and uses it only when the right PIN is typed." |
| 5.2 | Save the browser key's backup | OWNER | Only for a browser key. (app) "Save its backup." A PIN needs no file. Recommended for this owner: the **PIN** (nothing to lose with the browser). |
| 5.3 | A forgotten PIN | NOT YET | (app) "Reset it from the box's own page (the app's Reset PIN action)": no such page on this image (ASKS.md). |

## 6. The starter rules and real money

| # | step | who | what the owner sees |
|---|---|---|---|
| 6.1 | Sign the safe starter rules | CLICK | (app) Settings, Spending rules, "Start from the safe starter rules", "Review the change", then approve (key or PIN). It cannot be done for the owner: the rules are signed by the owner's approval key, which the box does not hold. |
| 6.2 | Confirm paying with real money | CLICK | (app) "One last step: confirm that the app may pay with real money. Until you do, it pays nothing." Tick the box, press **Start paying**. On purpose a person's act: it is the line between testing and money. |
| 6.3 | Restart after a change that needs one | OWNER (rare) | (module, on the app's page) "turn the box off and on again (your server provider's restart button is fine): everything starts by itself." Better: ASKS.md, "restart itself". |

## 7. Getting coins to the node and the first channel

**Needs newer app images than the ones pinned today (0.2.19, 2026-11-09).** The "Add money" page and the
key that lets the app open the first channel landed on 2026-11-10 to 11-14. With 0.2.19 the owner must
open the channel with `lncli` in a terminal (NOT YET). With a release after those changes, re-pinned:

| # | step | who | what the owner sees |
|---|---|---|---|
| 7.1 | Send XBT to the box | OWNER | It is the owner's money. (app) "Send XBT from any wallet or exchange to the address below. The app then moves it to your Lightning node, where it becomes the balance you pay shops with." and "Send at least 250,000 sats". |
| 7.2 | Wait, then check | CLICK | (app) "After you have sent it, give it about 10 minutes, then check." **Check for my deposit**. |
| 7.3 | Move it to the Lightning node | CLICK | (app) "3. Move it to your Lightning node", **Approve and move it** (key or PIN). The app asks the node for its address itself. |
| 7.4 | Open the first channel | CLICK | (app) the "Open your connection" form, to the shop node the app suggests on mainnet (Lightning Stream Genesis, reachable without Tor), approved with the key or PIN. |
| 7.5 | Wait for the channel | AUTO | A few confirmations, then minutes for the network. (ask) a line on Home: "Your connection is opening: about an hour. You can close this page." |

Two rules the owner never has to know, because this path keeps them:

- **XBT's own coins only.** A channel is used only if its coins can be traced to XBT alone (docs/LIMITS.md,
  "A channel is used only if its funding descends ... from a coin taken to exist on XBT alone"). Coins
  that pass through the Add money address meet that rule whatever wallet they came from. Coins sent
  straight to the Lightning node from a wallet that also held coins from before the split, which then
  only moved between segwit addresses, may not: such a channel is refused and must be closed and
  opened again. So the instructions must say "use Add money", never "send to your Lightning node".
- **Channels must be opened after the app runs (pruned node).** The image's node is pruned: the app can
  prove a channel only while the node still has its funding block (docs/LIMITS.md, lines 1351-1360). The
  Add money path opens the channel from inside the running app, so this always holds. A channel opened
  while the app was not running, longer ago than the node keeps blocks (at least the last 288, about two
  days), can never be used.

## 8. Allowing a seller and buying

| # | step | who | what the owner sees |
|---|---|---|---|
| 8.1 | Add the suggested shop | CLICK | (app) the Sellers page or an empty Browse offers the project's own shop in one click. |
| 8.2 | Allow the seller to be paid | CLICK | (app) a rules change adding that seller, approved with the key or PIN. It cannot be automatic: who may be paid is the owner's choice and the approval key's signature. |
| 8.3 | Buy | OWNER | It spends the owner's money: pick something, press buy. |

## 9. Keeping a copy

| # | step | who | notes |
|---|---|---|---|
| 9.1 | The channel proofs (`ln_funding.json` in the signer's `.run` folder) | NOT YET | Lost with the disk, every channel opened from this box stops paying through Lightning Stream until it is closed and opened again (docs/LIMITS.md, lines 1351-1360). No terminal-free download exists: ASKS.md, "Download a backup". (module) Start here says: "If this box's disk is lost, a channel you opened from it cannot pay through Lightning Stream again until it is closed and opened anew." |
| 9.2 | The rest of `/var/lib/lightning-stream/data` (keys, rules, tickets) | NOT YET | Same download. The browser approval key's backup is 5.2. |

## Count

| | before (first draft) | now (this module, images re-pinned) |
|---|---|---|
| steps in a terminal | 6: SSH tunnel; read the password file; read the seed file; `lncli newaddress`; `lncli connect` + `openchannel`; copy the data folder | **0** for the path to a first buy; 3 left outside it (remove the words from the box, channel backup, data backup), all asked for |
| steps in the browser | 7: log in, key, rules, real money, allow seller, buy, (create the wallet in a Lightning UI the image does not have) | 11: accept the certificate, open the app and paste its password, show and write down the words, key or PIN, rules, real money, send coins, check, move, open the channel, allow the seller (and buy) |
| of those, only the owner can do | | 4: write the words on paper, choose the key or PIN, send the coins, buy |

With today's pins (0.2.19) the channel still needs a terminal: 2 terminal steps until the images are
re-pinned (ASKS.md, first item).
