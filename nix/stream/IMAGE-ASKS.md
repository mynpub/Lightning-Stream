# Suggestions for datum-node-image: plugins beside the setup page

Context: a plugin (here Lightning Stream, a NixOS module added with `extendModules`, no change to the
image's files) serves its own page on another HTTPS port of the box. It reuses the setup page's login
from outside: the browser sends the setup page's `session` cookie to any port of the same host, and
the plugin's proxy asks `https://127.0.0.1:443/api/update-status` with that cookie on each request
(200: logged in; a redirect: not). It works, but leans on details that may change. These would make it
supported, and give owners one place to find their plugins.

1. **A session check endpoint.** For example `GET /api/session` on the setup page: `204` with a valid
   session, `401` without one, no body, nothing else read or run. A plugin's proxy (nginx
   `auth_request`, Caddy `forward_auth`) can then use it as it is, and `/api/update-status` stays free to
   change. Today a plugin must turn its redirect into a 401 itself, and each check reads the updater's
   files and asks systemd.

2. **Keep the cookie usable by such a check.** The session cookie today is `session`, `Path=/`, no
   `Domain`, `Secure`, `HttpOnly`, `SameSite=Strict`, in memory for 24 hours. Please keep it host-wide
   (no `__Host-` port tricks are needed, cookies ignore the port anyway) or say if it will change.

3. **A "Plugins" card on the status page.** A NixOS option a plugin sets, for example
   `services.node-wizard.plugins.<name> = { title; url = ":8443/"; description; }`, written into a
   JSON file the wizard reads, shown as a list of links ("Lightning Stream: open"). Owners otherwise
   have no way to learn the plugin's address.

4. **Return to the plugin after login.** `/login?next=` accepts only paths on the setup page. Allowing
   `next` to be the same host on a port listed by a plugin (item 3) would bring the owner back to the
   plugin's page after logging in.

5. **Share the certificate and key with plugins, read-only.** They are in `/var/lib/node-wizard`
   (0700) and a plugin reads them as root through systemd `LoadCredential`. A group (for example
   `node-wizard-tls`) with read access, or the files under `/run`, would make this explicit. Also: the
   certificate's names are fixed at first boot (`blake2b-node` and the addresses then); a plugin on the
   same host shares its warnings.

6. **Single sign-on to the plugin's own app** (the bigger step). If the setup page proxied the plugin
   as it proxies the gateway dashboard on 7443, it could add a header with a secret only it and the
   plugin know (a root-only file the plugin names), so the plugin's app skips its own password. That
   needs the plugin's app to accept such a secret too; for Lightning Stream that is on its own list.

7. **Plugin status on the status page.** Whether each plugin's service is running (a systemd unit name
   per plugin in item 3), so an owner can see "starting" during the first day's sync.

8. **Plain words on the status page before setup is finished.** A browser pass on a fresh box showed
   "Gateway · stopped (inactive)" and "Pool connection unknown" on `/status`. An owner who knows
   nothing reads that as a fault. Something like "Mining gateway: not started yet (it starts when the
   node has caught up)" would say what is true.

9. **Links must carry the real ports.** The gates and the plugin apps build links with ports 443 and
   8443. That is right on a real box; it only matters for testing through a remapped tunnel.
