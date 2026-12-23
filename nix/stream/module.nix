# NixOS module: Lightning Stream as a plugin beside an XBT node (Knots, BLAKE2b) and a Lightning
# Fork node on the same machine. Written for chrisguida/datum-node-image, but works on any NixOS host.
#
# It runs the project's own packaging/linux/docker-compose.yml with the images pinned there by digest:
# the programs the project tests, the same as on Umbrel and plain Linux. A first-boot step does what
# packaging/linux/install.sh does, without questions:
#   * makes the app's login password and the node RPC login (an rpcauth line for the node), kept under
#     /var/lib/lightning-stream/secrets, never in the Nix store;
#   * writes .env (0600) from the options below at every start;
#   * pulls the pinned images and starts the app;
#   * once the Lightning node's admin macaroon exists and the node answers, has the node bake the app's
#     narrow macaroons from it (read once, on standard input; never copied).
#
# Off by default. Every port of the app is on 127.0.0.1; the hashmaker, the Stream relay and the VPN
# are off. On datum-node-image one port is opened (web.port, 8443): a small nginx that serves the
# app's page over HTTPS with the setup page's own certificate, and only to a browser that is logged
# in to the setup page (it asks the setup page, for every request, whether the browser's session is
# valid). The app's own password still guards the app behind it; a "Start here" page behind the same
# check shows it, so the owner never opens a terminal. HANDS-OFF.md has the owner's whole path.
{
  config,
  lib,
  pkgs,
  options,
  ...
}:
let
  cfg = config.services.lightning-stream;
  inherit (lib)
    mkOption
    mkEnableOption
    mkIf
    types
    ;

  # ---- the pinned images: from the project's files, not retyped ------------------------------------
  composeFile = ../../packaging/linux/docker-compose.yml;
  composeText = builtins.readFile composeFile;
  lockLines = lib.filter (l: l != "" && !lib.hasPrefix "#" l) (
    lib.splitString "\n" (builtins.readFile ../../packaging/images.lock)
  );
  images = lib.listToAttrs (
    map (
      l:
      let
        p = lib.filter (x: x != "") (lib.splitString " " l);
      in
      lib.nameValuePair (lib.elemAt p 0) (lib.elemAt p 1)
    ) lockLines
  );
  # every image the lock names is pinned in the compose file (packaging/pin_images.py keeps them so)
  notPinned = lib.filter (ref: !lib.hasInfix ref composeText) (lib.attrValues images);

  # ---- NixOS-specific texts the UI shows (the compose file's say "docker compose ...") -----------------
  override = (pkgs.formats.yaml { }).generate "lightning-stream-nixos.yml" (lib.recursiveUpdate {
    services.ui.environment = {
      XBT_UI_RESTART_HINT =
        if web.enable then
          "turn the box off and on again (your server provider's restart button is fine): everything starts by itself. With a terminal: sudo systemctl restart lightning-stream"
        else
          "on the server, run: sudo systemctl restart lightning-stream";
      XBT_UI_RELAY_START_HINT = "set services.lightning-stream.relay.enable = true in the NixOS configuration and switch";
    }
    # A seller's own page opens on ports of its own (33521-33524), one origin each.
    // lib.optionalAttrs web.enable {
      # With web.sellerPages, nginx serves them over HTTPS on ports.apps (behind the same login) and the
      # app listens on ports.appsLocal instead; the app's links use ports.apps. Off: no seller pages.
      XBT_UI_APP_PORTS = lib.optionalString web.sellerPages (lib.concatMapStringsSep "," toString cfg.ports.apps);
      XBT_UI_APP_BIND_PORTS = lib.optionalString web.sellerPages (lib.concatMapStringsSep "," toString cfg.ports.appsLocal);
      # every request reaches the app (on loopback) through nginx, which asks for the setup page's login
      # first: Keys may then reset a lost approval key, after a day (an app older than that ignores it)
      XBT_UI_BEHIND_BOX_LOGIN = "1";
      # nginx adds X-XBT-Proxy-Login: <this file's secret> to every request the setup page's login let
      # through, and replaces any such header a browser sends: the app then takes the request as the
      # owner's, with no password of its own (an app older than that ignores it)
      XBT_UI_PROXY_LOGIN_TOKEN_FILE = proxyLoginInContainer;
    }
    # Add money asks, once, that the wallet's 24 words are written down, and links the page that shows them
    // lib.optionalAttrs (web.enable && web.seedFile != null) {
      XBT_UI_SEED_PAGE = "/_box/seed";
    }
    # Sell offers room to be paid, bought from this shop (an app older than that ignores it)
    // lib.optionalAttrs (cfg.leaseShop != null) {
      XBT_UI_LEASE_SHOP = cfg.leaseShop;
    };
  } (lib.optionalAttrs web.enable {
    services.ui.volumes = [ "${proxyLoginToken}:${proxyLoginInContainer}:ro" ];
  }));

  # ---- the browser page: nginx in front of the app, behind the setup page's login ------------------
  web = cfg.web;
  hasWizard = lib.hasAttrByPath [ "services" "node-wizard" "enable" ] options && config.services.node-wizard.enable;
  wizardPort = if hasWizard then config.services.node-wizard.port else 443;
  wizardPortText = lib.optionalString (wizardPort != 443) ":${toString wizardPort}";
  webUnit = "lightning-stream-web";
  webRun = "/run/${webUnit}";
  # the secret nginx shows the app (made once, kept; only root on the host and the app's container read it)
  proxyLoginToken = "${secrets}/proxy-login-token";
  proxyLoginInContainer = "/run/xbt-proxy-login-token";
  webCred = "/run/credentials/${webUnit}.service";
  uiPasswordSource = if cfg.ui.passwordFile == null then "${secrets}/ui-password" else cfg.ui.passwordFile;

  pageHead = title: ''
    <!doctype html>
    <html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${title}</title>
    <style>
      body{font-family:system-ui,sans-serif;max-width:40rem;margin:2rem auto;padding:0 1rem;line-height:1.5;color:#1d1d1f}
      h1{font-size:1.5rem} h2{font-size:1.15rem;margin-top:2rem}
      .box{border:1px solid #ccc;border-radius:8px;padding:1rem;margin:1rem 0}
      code,.words{font-family:ui-monospace,monospace;font-size:1.15rem;word-break:break-all}
      .words li{margin:.2rem 0}
      a.button,button{display:inline-block;background:#0a5;color:#fff;border:0;border-radius:6px;padding:.6rem 1rem;font-size:1rem;text-decoration:none;cursor:pointer}
      .warn{background:#fff4e0;border-color:#e0a040}
      small{color:#555}
    </style></head><body>
  '';

  # what a browser not logged in to the setup page sees (nginx's return text: $host is checked first)
  loginNeeded = lib.concatStrings [
    (pageHead "Log in to your box first")
    "<h1>Log in to your box first</h1>"
    "<p>Lightning Stream opens only for the person logged in to the setup page of this box.</p>"
    "<p><a class=\"button\" href=\"https://$host${wizardPortText}/login\">Open the setup page and log in</a></p>"
    "<p>Then come back to this page and press: <a href=\"\">I have logged in, try again</a>.</p>"
    "</body></html>"
  ];

  startPage = pkgs.writeText "lightning-stream-start.html" ''
    ${pageHead "Lightning Stream: start here"}
    <h1>Lightning Stream</h1>
    <p>You are logged in to your box. Lightning Stream has a password of its own, made for you when it was installed:</p>
    <div class="box"><code id="pw"><!--# include virtual="/_box/raw/password" --></code>
    <p><button type="button" onclick="navigator.clipboard.writeText(document.getElementById('pw').textContent.trim()).then(()=>{this.textContent='Copied'})">Copy the password</button></p></div>
    <p>Press the button below, paste the password and press <b>Log in</b>. Your browser can remember it for next time.</p>
    <p><a class="button" href="/login?box=1">Open Lightning Stream</a></p>

    <h2>Your Lightning wallet's 24 words</h2>
    <p>Your box made a Lightning wallet for you. Write its 24 words on paper before you put money in it:
    <a href="/_box/seed">show my 24 words</a>.</p>

    <h2>Keep a copy</h2>
    <p>Lightning Stream keeps its keys, your spending rules and its proof of your channels on this box.
    If this box's disk is lost, a channel you opened from it cannot pay through Lightning Stream again until it is closed and opened anew.
    Your approval key lives in this browser: when the app offers its backup, save it.</p>
    <p><small>The box's address and port for this page: bookmark it now.</small></p>
    </body></html>
  '';

  seedPage = pkgs.writeText "lightning-stream-seed.html" ''
    ${pageHead "Your Lightning wallet's 24 words"}
    <h1>Your Lightning wallet's 24 words</h1>
    <div class="box warn">
    <p><b>Anyone who sees these words can take the money in your Lightning wallet.</b></p>
    <p>Write them on paper, in order, and keep the paper somewhere safe. Do not take a photo of them,
    and never type them into a website, a chat or an email. Nobody, not us, not support, will ever ask for them.</p>
    </div>
    <pre id="seed" class="words" hidden><!--# include virtual="/_box/raw/seed" --></pre>
    <ol id="list" class="words"></ol>
    <p id="none" hidden>Your Lightning wallet is still being made. Come back in a few minutes.</p>
    <script>
      const w = document.getElementById('seed').textContent.trim().split(/\s+/).filter(Boolean);
      if (w.length === 24) { for (const x of w) { const li = document.createElement('li'); li.textContent = x; document.getElementById('list').appendChild(li); } }
      else { document.getElementById('none').hidden = false; }
    </script>
    <p>The words bring back the coins in the wallet itself if this box breaks. Coins inside an open channel need the
    wallet's channel backup as well, which this box does not offer as a download yet.</p>
    <p><a href="/_box/start">Back</a></p>
    </body></html>
  '';

  pageHeaders = ''
    add_header Cache-Control "no-store" always;
    add_header X-Frame-Options "DENY" always;
    add_header X-Content-Type-Options "nosniff" always;
    add_header Referrer-Policy "no-referrer" always;
    add_header Content-Security-Policy "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'" always;
  '';

  # Everything is in this one file; it is in the Nix store and holds no secret (the certificate, its
  # key and the app's password come as systemd credentials, the seed as a copy in /run).
  nginxConf = pkgs.writeText "lightning-stream-web.conf" ''
    daemon off;
    pid ${webRun}/nginx.pid;
    error_log stderr warn;
    worker_processes 1;
    events { worker_connections 256; }
    http {
      access_log off;
      server_tokens off;
      client_body_temp_path ${webRun}/client_body;
      proxy_temp_path ${webRun}/proxy;
      fastcgi_temp_path ${webRun}/fastcgi;
      uwsgi_temp_path ${webRun}/uwsgi;
      scgi_temp_path ${webRun}/scgi;
      types { text/html html; text/plain txt; }
      default_type application/octet-stream;

      # The setup page's answers are kept 30 s per session, in memory (/run): a page of the app loads
      # many files, each checked. A session the setup page ends (log out) stops working here within 30 s.
      proxy_cache_path ${webRun}/auth levels=1 keys_zone=ls_auth:1m max_size=8m inactive=2m use_temp_path=off;

      map $http_upgrade $ls_connection { default upgrade; "" close; }
      # the app's own login page, asked for by a browser (GET, not the form's POST): our "start here"
      # page first (/_box/start), which shows the password; it links back with ?box=1
      map "$request_method:$arg_box" $ls_to_start { "GET:" 1; default 0; }
      map $cookie_session $ls_no_session { "" 1; default 0; }

      server {
        listen ${toString web.port} ssl;
        ${lib.optionalString config.networking.enableIPv6 "listen [::]:${toString web.port} ssl;"}
        ssl_certificate ${webCred}/tls.crt;
        ssl_certificate_key ${webCred}/tls.key;
        ssl_protocols TLSv1.2 TLSv1.3;
        # plain http:// typed at this port: go to https://
        error_page 497 =301 https://$host:$server_port$request_uri;

        # a host name of letters, digits, dots, colons and brackets only: it is written into pages
        if ($host !~ "^[a-z0-9._:\[\]-]+$") { return 400; }

        # Every request: is this browser logged in to the setup page?
        auth_request /_box/check;
        error_page 401 = @ls_login;

        ${boxCheck}
        location @ls_denied { auth_request off; return 401; }
        location @ls_login {
          auth_request off;
          ${pageHeaders}
          default_type text/html;
          return 401 '${loginNeeded}';
        }

        location = /_box/start {
          ${pageHeaders}
          ssi on;
          default_type text/html;
          alias ${startPage};
        }
        location = /_box/seed {
          ${pageHeaders}
          ssi on;
          ssi_silent_errors on;
          default_type text/html;
          alias ${seedPage};
        }
        location = /_box/raw/password { internal; default_type text/plain; alias ${webCred}/ui-password; }
        location = /_box/raw/seed { internal; default_type text/plain; alias ${webRun}/seed.txt; }
        location /_box/ { return 404; }

        location = /login {
          if ($ls_to_start) { return 302 /_box/start; }
          include ${proxyToApp};
        }
        location / {
          include ${proxyToApp};
        }
      }
      ${lib.optionalString web.sellerPages sellerServers}
    }
  '';

  # Every server asks the setup page about the browser's session first (its answer cached 30 s).
  boxCheck = ''
    location = /_box/check {
      internal;
      auth_request off;
      # the size limit is checked again here against the main request's Content-Length, so it must
      # match the proxied locations' (the default 1m turned a 2 MiB file piece into a 500)
      client_max_body_size 64m;
      # /api/session answers 204 or 401 (no redirect); an older setup page has none, so the
      # default asks an authenticated page instead: 200 with a valid session, a redirect to its
      # login without one (made a 401 below)
      proxy_pass https://127.0.0.1:${toString wizardPort}${web.sessionCheckPath};
      proxy_method GET;
      proxy_pass_request_body off;
      proxy_set_header Content-Length "";
      proxy_set_header Host 127.0.0.1;
      # only the setup page's session cookie, nothing of the app's
      proxy_set_header Cookie "session=$cookie_session";
      proxy_ssl_verify on;
      proxy_ssl_trusted_certificate ${webCred}/tls.crt;
      proxy_ssl_name blake2b-node;
      proxy_intercept_errors on;
      error_page 301 302 303 307 308 = @ls_denied;
      proxy_cache ls_auth;
      proxy_cache_key $cookie_session;
      proxy_cache_valid 200 204 30s;
      proxy_no_cache $ls_no_session;
      proxy_cache_bypass $ls_no_session;
      proxy_ignore_headers Cache-Control Expires Set-Cookie;
    }
  '';

  # A seller's page: its own HTTPS port (ports.apps), one origin each, behind the same login; the app
  # serves it on loopback at the matching ports.appsLocal. No login page here: it opens in the app's
  # frame, from a browser already in.
  sellerServers = lib.concatStrings (
    lib.zipListsWith (pub: local: ''
      server {
        listen ${toString pub} ssl;
        ${lib.optionalString config.networking.enableIPv6 "listen [::]:${toString pub} ssl;"}
        ssl_certificate ${webCred}/tls.crt;
        ssl_certificate_key ${webCred}/tls.key;
        ssl_protocols TLSv1.2 TLSv1.3;
        error_page 497 =301 https://$host:$server_port$request_uri;
        if ($host !~ "^[a-z0-9._:\[\]-]+$") { return 400; }
        auth_request /_box/check;
        ${boxCheck}
        location @ls_denied { auth_request off; return 401; }
        location / {
          proxy_pass http://127.0.0.1:${toString local};
          proxy_http_version 1.1;
          proxy_set_header Host $http_host;
          proxy_set_header X-Forwarded-Proto https;
          proxy_set_header X-Forwarded-Host $http_host;
          proxy_set_header Upgrade $http_upgrade;
          proxy_set_header Connection $ls_connection;
          # the app keeps only this port's own cookies for the seller (seller_app.rs own_cookies)
          include ${webRun}/proxy-login.conf;
          proxy_buffering off;
          proxy_read_timeout 300s;
          client_max_body_size 64m;
        }
      }
    '') cfg.ports.apps cfg.ports.appsLocal
  );

  proxyToApp = pkgs.writeText "lightning-stream-web-proxy.conf" ''
    proxy_pass http://127.0.0.1:${toString cfg.ports.ui};
    proxy_http_version 1.1;
    proxy_set_header Host $http_host;
    proxy_set_header X-Forwarded-Proto https;
    proxy_set_header X-Forwarded-Host $http_host;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection $ls_connection;
    # The browser sends the setup page's cookies here too (a cookie is not kept to one port): the app
    # gets its own cookie only, as the setup page's proxy on 7443 drops its cookies before the gateway.
    proxy_set_header Cookie "xbtui=$cookie_xbtui";
    # X-XBT-Proxy-Login: <secret>, written at start (the secret is not in the store). Set here, so a
    # header of that name from the browser never reaches the app.
    include ${webRun}/proxy-login.conf;
    proxy_buffering off;
    proxy_read_timeout 300s;
    client_max_body_size 64m;
  '';

  # the Lightning wallet's 24 words, copied (as root) where nginx can show them; nothing if not made yet
  webPrepare = pkgs.writeShellScript "lightning-stream-web-prepare" ''
    set -euo pipefail
    PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    ${makeProxyLoginToken}
    owner=$(stat -c %u ${webRun})
    ( umask 077
      printf 'proxy_set_header X-XBT-Proxy-Login "%s";\n' "$(tr -d '\n' < ${proxyLoginToken})" > ${webRun}/proxy-login.conf )
    chown "$owner" ${webRun}/proxy-login.conf
    rm -f ${webRun}/seed.txt
    ${lib.optionalString (web.seedFile != null) ''
      if [ -s ${lib.escapeShellArg web.seedFile} ]; then
        install -m 0400 -o "$(stat -c %u ${webRun})" ${lib.escapeShellArg web.seedFile} ${webRun}/seed.txt
      fi
    ''}
  '';

  # The proxy's login secret: made once, letters and digits only (it goes into an nginx string). 0444 in
  # the root-only secrets dir: no other host user reaches it; the bind mount gives it to the app's
  # container alone, whatever user the app runs as.
  makeProxyLoginToken = ''
    mkdir -p ${secrets}
    chmod 0700 ${secrets}
    if ! [ -s ${proxyLoginToken} ]; then
      head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > ${proxyLoginToken}.tmp
      mv ${proxyLoginToken}.tmp ${proxyLoginToken}
    fi
    chmod 0444 ${proxyLoginToken}
  '';

  # made once, kept across restarts and rebuilds
  uiPassword = pkgs.writeShellScript "lightning-stream-ui-password" ''
    set -euo pipefail
    umask 077
    PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    mkdir -p ${secrets}
    chmod 0700 ${secrets}
    [ -s ${secrets}/ui-password ] || head -c 18 /dev/urandom | base64 | tr '+/' '-_' > ${secrets}/ui-password
  '';

  dir = cfg.stateDir;
  dataDir = "${dir}/data";
  secrets = "${dir}/secrets";
  profiles =
    lib.optional cfg.hashmaker.enable "hashmaker"
    ++ lib.optional cfg.relay.enable "relay"
    ++ lib.optional cfg.vpn.enable "vpn";
  docker = "${config.virtualisation.docker.package}/bin/docker";
  compose = lib.concatStringsSep " " (
    [
      docker
      "compose"
      "--project-name"
      cfg.projectName
      "--project-directory"
      dir
      "--env-file"
      "${dir}/.env"
      "-f"
      "${composeFile}"
      "-f"
      "${override}"
    ]
    ++ lib.concatMap (p: [
      "--profile"
      p
    ]) profiles
  );

  bundled = cfg.gateway.mode == "bundled";
  rpcGenerated = cfg.node.rpcPasswordFile == null;
  relays = lib.concatStringsSep "," cfg.relays;

  # .env without the secrets, which the setup step adds from files
  settings = {
    COMPOSE_PROJECT_NAME = cfg.projectName;
    COMPOSE_PROFILES = lib.concatStringsSep "," profiles;
    LS_DATA_DIR = dataDir;
    LS_CHAIN = cfg.chain;
    LS_LND_REST = cfg.lightning.rest;
    LS_LND_TLS_CERT = cfg.lightning.tlsCert;
    LS_NODE_RPC_HOST = cfg.node.rpcHost;
    LS_NODE_RPC_PORT = toString cfg.node.rpcPort;
    LS_NODE_RPC_USER = cfg.node.rpcUser;
    LS_DATUM_GATEWAY = cfg.gateway.mode;
    LS_DATUM = if bundled then "127.0.0.1:23339" else cfg.gateway.own.stratum;
    LS_GATEWAY_API = if bundled then "127.0.0.1:${toString cfg.ports.datumApi}" else cfg.gateway.own.api;
    LS_DATUM_OWN = if bundled then "" else cfg.gateway.own.stratum;
    LS_DATUM_API_PORT = toString cfg.ports.datumApi;
    LS_BUNDLED_GATEWAY = if bundled then "127.0.0.1:23339" else "off";
    LS_DATUM_USER = cfg.gateway.user;
    LS_HASHMAKER = if cfg.hashmaker.enable then "1" else "0";
    LS_LAN_HOST = cfg.hashmaker.lanHost;
    LS_UI_HASHMAKER = lib.optionalString cfg.hashmaker.enable "http://127.0.0.1:23342";
    LS_UI_HASHMAKER_SLICES = lib.optionalString cfg.hashmaker.enable "http://127.0.0.1:23344";
    LS_RELAY = if cfg.relay.enable then "1" else "0";
    LS_VPN = if cfg.vpn.enable then "1" else "0";
    LS_VPN_PORT = toString cfg.vpn.port;
    LS_VPN_ENDPOINT = cfg.vpn.endpoint;
    LS_VPN_REGION = cfg.vpn.region;
    LS_UI_PORT = toString cfg.ports.ui;
    LS_MCP_PORT = toString cfg.ports.mcp;
    LS_CONNECTOR_PORT = toString cfg.ports.connector;
    LS_APP_PORTS = lib.concatMapStringsSep "," toString cfg.ports.apps;
    LS_GW_PORT = toString cfg.ports.shop;
    LS_HASHTAKER_CONTROL_PORT = toString cfg.ports.hashtakerControl;
    LS_FILES_PORT = toString cfg.ports.files;
    LS_RELAYS = relays;
  }
  // cfg.extraSettings;

  # .env is written the way install.sh writes it: a plain value as it is, any other in single quotes
  writeEnv = pkgs.writeShellScript "lightning-stream-env" ''
    set -euo pipefail
    umask 077
    PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    die() { echo "lightning-stream: $*" >&2; exit 1; }
    line() {
      case $2 in *"'"*) die "$1 may not contain a single quote" ;; esac
      if [[ $2 =~ ^[A-Za-z0-9_./:,@+-]*$ ]]; then printf '%s=%s\n' "$1" "$2"; else printf "%s='%s'\n" "$1" "$2"; fi
    }
    secret() { tr -d '\n' < "$1"; }
    mkdir -p ${secrets} ${dataDir}
    chmod 0700 ${secrets}

    # the app's password: made once by lightning-stream-ui-password.service, or the owner's file
    ui=${lib.escapeShellArg uiPasswordSource}
    ${
      if rpcGenerated then
        ''rpc=${secrets}/node-rpc-password''
      else
        "rpc=${lib.escapeShellArg cfg.node.rpcPasswordFile}"
    }
    [ -s "$ui" ] || die "the UI password file $ui is empty or missing"
    [ -s "$rpc" ] || die "the node RPC password file $rpc is empty or missing"

    [ -e ${lib.escapeShellArg cfg.lightning.tlsCert} ] \
      || die "no Lightning node certificate at ${cfg.lightning.tlsCert} yet (is the Lightning node running?); trying again later"
    # the app's services run as their own users (uid 10001, 10005, 10007), which read it
    perm=$(stat -L -c %a ${lib.escapeShellArg cfg.lightning.tlsCert})
    (( ''${perm: -1} & 4 )) \
      || echo "lightning-stream: warning: ${cfg.lightning.tlsCert} is not readable by other users; the app cannot reach the Lightning node until it is (it is a public certificate: 0644 is fine)" >&2

    {
      echo "# Written by the NixOS module services.lightning-stream at every start: edit the NixOS options, not this file."
      ${lib.concatStringsSep "\n      " (
        lib.mapAttrsToList (k: v: "line ${lib.escapeShellArg k} ${lib.escapeShellArg v}") settings
      )}
      line LS_UI_PASSWORD "$(secret "$ui")"
      line LS_NODE_RPC_PASS "$(secret "$rpc")"
    } > ${dir}/.env.tmp
    mv ${dir}/.env.tmp ${dir}/.env
  '';

  # The node's half of the RPC login: an rpcauth line (a salted HMAC, not the password) that the node's
  # config includes. Made before the node starts, from a password made here once.
  rpcauth = pkgs.writeShellScript "lightning-stream-rpcauth" ''
    set -euo pipefail
    umask 077
    PATH=${
      lib.makeBinPath [
        pkgs.coreutils
        pkgs.openssl
      ]
    }
    mkdir -p ${secrets}
    chmod 0700 ${secrets}
    pw=${secrets}/node-rpc-password
    [ -s $pw ] || head -c 24 /dev/urandom | base64 | tr -d '/+=\n' > $pw
    salt=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
    # as Knots' share/rpcauth/rpcauth.py: HMAC-SHA256 keyed with the salt's hex text
    hmac=$(tr -d '\n' < $pw | openssl dgst -sha256 -hmac "$salt" -r | cut -d' ' -f1)
    printf 'rpcauth=%s:%s$%s\n' ${lib.escapeShellArg cfg.node.rpcUser} "$salt" "$hmac" > ${dir}/node-rpcauth.conf.tmp
    ${lib.optionalString (cfg.node.bitcoindInstance != null) ''
      chgrp ${config.services.bitcoind.${cfg.node.bitcoindInstance}.group} ${dir}/node-rpcauth.conf.tmp
    ''}
    chmod 0640 ${dir}/node-rpcauth.conf.tmp
    mv ${dir}/node-rpcauth.conf.tmp ${dir}/node-rpcauth.conf
  '';

  start = pkgs.writeShellScript "lightning-stream-start" ''
    set -euo pipefail
    ${lib.optionalString web.enable ''
      ( PATH=${lib.makeBinPath [ pkgs.coreutils ]}; ${makeProxyLoginToken} )
    ''}
    ${writeEnv}
    ${compose} config -q
    ${lib.optionalString cfg.pull "${compose} --profile setup pull -q"}
    ${compose} up -d
    # as install.sh: wait for the page to answer
    for _ in $(seq 90); do
      id=$(${compose} ps -q ui)
      h=$(${docker} inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{end}}' "$id" 2>/dev/null || true)
      [ "$h" = healthy ] && exit 0
      sleep 2
    done
    echo "lightning-stream: the app's page did not come up: ${compose} logs ui" >&2
    exit 1
  '';

  nodeKeys = pkgs.writeShellScript "lightning-stream-node-keys" ''
    set -euo pipefail
    if [ -s ${dataDir}/run/ln/rail.macaroon ]; then
      echo "lightning-stream: the app's Lightning keys are already made; keeping them"
      exit 0
    fi
    # standard input is the admin macaroon (StandardInput=file:), read once by the one-shot and not kept
    ${compose} --profile setup run --rm -T node-keys
  '';

  lightningUnits = lib.optional (cfg.lightning.unit != null) cfg.lightning.unit;
  nodeUnits = lib.optional (
    cfg.node.bitcoindInstance != null
  ) "bitcoind-${cfg.node.bitcoindInstance}.service";

  # Ports already used on datum-node-image and by the plugins beside it: the image (SSH 22, setup page
  # 80/443/7443, node 8332/8333, its DATUM gateway 23334/7152), Lightning Fork (8080, 10009, 9735) and
  # Shoal (6884, 3333, 46884, 48332, 28332).
  ourPorts =
    [
      cfg.ports.ui
      cfg.ports.files
      cfg.ports.connector
      cfg.ports.mcp
      cfg.ports.shop
      cfg.ports.hashtakerControl
      cfg.ports.datumApi
      23339 # the Stream Gateway's stratum (fixed in the compose file)
      33540 # the AI endpoint (fixed in the compose file)
    ]
    ++ cfg.ports.apps
    ++ lib.optionals (web.enable && web.sellerPages) cfg.ports.appsLocal
    ++ lib.optionals cfg.hashmaker.enable [
      23340
      23341
      23342
      23344
    ]
    ++ lib.optionals cfg.relay.enable [ 443 ]
    ++ lib.optionals cfg.vpn.enable [ 51880 ];
  ourPortsAll = ourPorts ++ lib.optional web.enable web.port;
  clashes = lib.filter (p: lib.elem p cfg.reservedPorts) ourPortsAll;
  dupes = lib.filter (p: lib.count (q: q == p) ourPortsAll > 1) (lib.unique ourPortsAll);
  wizardOn443 =
    lib.hasAttrByPath [ "services" "node-wizard" "enable" ] options
    && config.services.node-wizard.enable
    && config.services.node-wizard.port == 443;
in
{
  options.services.lightning-stream = {
    enable = mkEnableOption "Lightning Stream (paid peer-to-peer streaming on XBT Lightning), from the project's pinned container images";

    stateDir = mkOption {
      type = types.str;
      default = "/var/lib/lightning-stream";
      description = "Holds .env (0600), secrets/ and data/ (the app's keys, spending rules and tickets: back it up).";
    };

    projectName = mkOption {
      type = types.str;
      default = "lightning-stream";
      description = "The Compose project name; containers are named after it.";
    };

    chain = mkOption {
      type = types.enum [
        "main"
        "test"
        "testnet4"
        "signet"
        "regtest"
      ];
      default = "main";
      description = "The chain as the node names it (getblockchaininfo), not \"mainnet\".";
    };

    leaseShop = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "npub1…";
      description = "The shop that sells room to be paid (a channel opened back to this box's node for a fee), as its shop key. The Sell page then says how much the box can be paid and offers to buy more. Null: nothing is offered.";
    };
    pull = mkOption {
      type = types.bool;
      default = true;
      description = "Pull the pinned images at each start (a no-op once they are there). Off for an image that has them loaded already.";
    };

    ui.passwordFile = mkOption {
      type = types.nullOr types.str;
      default = null;
      description = "File with the app's login password. Null: one is made at first boot, in <stateDir>/secrets/ui-password. With web.enable, the \"Start here\" page shows it to the browser logged in to the setup page.";
    };

    web = {
      enable = mkOption {
        type = types.bool;
        default = hasWizard;
        defaultText = lib.literalExpression "config.services.node-wizard.enable";
        description = ''
          Serve the app's page at https://<the box>:<web.port>/ with the setup page's (services.node-wizard)
          certificate, only to a browser logged in to the setup page: nginx asks the setup page about the
          browser's session on every request. The app's own password still applies; a "Start here" page
          behind the same check shows it. Needs services.node-wizard.
        '';
      };
      port = mkOption {
        type = types.port;
        default = 8443;
        description = "The HTTPS port of the app's page.";
      };
      openFirewall = mkOption {
        type = types.bool;
        default = true;
        description = "Open web.port in the firewall (the only port this module opens by default).";
      };
      wizardStateDir = mkOption {
        type = types.str;
        default = "/var/lib/node-wizard";
        description = "Where the setup page keeps tls.crt and tls.key (read as systemd credentials, not copied to disk).";
      };
      sellerPages = mkOption {
        type = types.bool;
        default = false;
        description = "Serve sellers' own pages (opened inside the app) over HTTPS on ports.apps, behind the setup page's login. Needs an app that takes XBT_UI_APP_BIND_PORTS: an older one would bind ports.apps itself and clash with nginx.";
      };
      sessionCheckPath = mkOption {
        type = types.str;
        default = "/api/update-status";
        example = "/api/session";
        description = "The setup page's path nginx asks whether a browser is logged in. /api/session (204 or 401) where the setup page has it (the image's plugin list does); the default, any authenticated page, works with older setup pages.";
      };
      seedFile = mkOption {
        type = types.nullOr types.str;
        default = "/var/lib/lightning-fork-secrets/seed.txt";
        description = "The Lightning wallet's 24 words (nix/lightning-fork writes them there), shown on /_box/seed to the browser logged in to the setup page, so the owner can write them down without a terminal. Null: not shown.";
      };
    };

    node = {
      bitcoindInstance = mkOption {
        type = types.nullOr types.str;
        default = "blake2b";
        description = "The services.bitcoind instance the app uses (datum-node-image's is \"blake2b\"). With a made password, its config includes the app's rpcauth line. Null: a node not run by this NixOS.";
      };
      rpcHost = mkOption {
        type = types.str;
        default = "127.0.0.1";
      };
      rpcPort = mkOption {
        type = types.port;
        default = 8332;
      };
      rpcUser = mkOption {
        type = types.str;
        default = "lightning-stream";
      };
      rpcPasswordFile = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "File with the node RPC password for rpcUser, if you made the login yourself. Null: a password is made at first start and the node gets an rpcauth line for it (a cookie cannot be used: it changes at every node restart).";
      };
    };

    lightning = {
      rest = mkOption {
        type = types.str;
        default = "https://127.0.0.1:8080";
        description = "The Lightning node's REST address.";
      };
      tlsCert = mkOption {
        type = types.str;
        default = "/var/lib/lightning-fork/tls.cert";
        description = "The Lightning node's tls.cert. It must be readable by other users (0644).";
      };
      adminMacaroon = mkOption {
        type = types.nullOr types.str;
        default = "/var/lib/lightning-fork/data/chain/bitcoin/mainnet/admin.macaroon";
        description = "Read once to have the node bake the app's narrow macaroons, as soon as it exists and the node answers. Never copied. Null: skip; paste narrow macaroons on the app's Lightning and Sell pages instead.";
      };
      unit = mkOption {
        type = types.nullOr types.str;
        default = "lightning-fork.service";
        description = "The Lightning node's systemd unit, to start after.";
      };
    };

    gateway = {
      mode = mkOption {
        type = types.enum [
          "bundled"
          "own"
        ];
        default = "bundled";
        description = "Where rented hashrate goes: the app's own Stream Gateway (masks its jobs; stratum 127.0.0.1:23339), or your own DATUM gateway. A stock DATUM gateway, such as this image's on 23334, does not mask its jobs, so with \"own\" every rental is refused.";
      };
      own.stratum = mkOption {
        type = types.str;
        default = "127.0.0.1:23334";
      };
      own.api = mkOption {
        type = types.str;
        default = "127.0.0.1:7152";
      };
      user = mkOption {
        type = types.str;
        default = "rented";
        description = "The user name rented miners use on the gateway.";
      };
    };

    hashmaker = {
      enable = mkEnableOption "the hashmaker (rent this machine's miners out)";
      lanHost = mkOption {
        type = types.str;
        default = "";
        description = "The LAN address your miners point at (port 23340).";
      };
      openFirewall = mkOption {
        type = types.bool;
        default = false;
        description = "Open 23340 (miners). Keep it on a LAN; a VPS has none.";
      };
    };

    relay.enable = mkEnableOption "the built-in Stream relay (public TCP 443 and UDP 7842; clashes with the image's setup page on 443)";

    vpn = {
      enable = mkEnableOption "the VPN service (UDP 51820)";
      port = mkOption {
        type = types.port;
        default = 51820;
      };
      endpoint = mkOption {
        type = types.str;
        default = "";
        description = "host:port your devices reach this machine on.";
      };
      region = mkOption {
        type = types.str;
        default = "";
        description = "Two-letter country, to announce this box as an exit; empty: not announced.";
      };
    };

    relays = mkOption {
      type = types.listOf types.str;
      default = [
        "wss://relay.lazarus-xbt.xyz"
        "wss://relay.kilombino.com"
        "wss://relay.damus.io"
        "wss://nos.lol"
      ];
      description = "Nostr relays the app reads listings from.";
    };

    ports = {
      ui = mkOption {
        type = types.port;
        default = 8482;
        description = "The app's page, on 127.0.0.1 only. From a browser: web.port; without the setup page, an SSH tunnel.";
      };
      shop = mkOption {
        type = types.port;
        default = 8402;
      };
      files = mkOption {
        type = types.port;
        default = 8486;
      };
      connector = mkOption {
        type = types.port;
        default = 8484;
      };
      mcp = mkOption {
        type = types.port;
        default = 33511;
      };
      apps = mkOption {
        type = types.listOf types.port;
        default = [
          33521
          33522
          33523
          33524
        ];
      };
      appsLocal = mkOption {
        type = types.listOf types.port;
        default = [
          33531
          33532
          33533
          33534
        ];
        description = "With web.sellerPages: where the app serves sellers' pages on loopback, one for each of ports.apps (same order), which nginx then serves over HTTPS.";
      };
      hashtakerControl = mkOption {
        type = types.port;
        default = 23343;
      };
      datumApi = mkOption {
        type = types.port;
        default = 7153;
        description = "The Stream Gateway's API (7153, so it does not take the image gateway's 7152).";
      };
    };

    reservedPorts = mkOption {
      type = types.listOf types.port;
      default = [
        22
        80
        443
        7443
        8332
        8333
        23334
        7152
        8080
        10009
        9735
        6884
        3333
        46884
        48332
        28332
      ];
      description = "Ports the image and its other plugins use; the app's ports must not be among them.";
    };

    extraSettings = mkOption {
      type = types.attrsOf types.str;
      default = { };
      example = {
        LS_AI_BIND = "0.0.0.0:33540";
      };
      description = "More .env settings the compose file reads (no secrets: they would be in the Nix store).";
    };
  };

  config = mkIf cfg.enable {
    assertions = [
      {
        assertion = notPinned == [ ];
        message = "services.lightning-stream: packaging/images.lock pins images the compose file does not: ${toString notPinned}. Run packaging/pin_images.py.";
      }
      {
        assertion = clashes == [ ];
        message = "services.lightning-stream: ports ${toString clashes} are taken by the image or its other plugins (reservedPorts).";
      }
      {
        assertion = dupes == [ ];
        message = "services.lightning-stream: ports ${toString dupes} are given to two of the app's services.";
      }
      {
        assertion = !(cfg.relay.enable && wizardOn443);
        message = "services.lightning-stream: the Stream relay takes public port 443, which the image's setup page (services.node-wizard) holds.";
      }
      {
        assertion = !cfg.hashmaker.enable || cfg.hashmaker.lanHost != "";
        message = "services.lightning-stream: the hashmaker needs hashmaker.lanHost.";
      }
      {
        # the page is only ever served behind the setup page's login; without it, use an SSH tunnel
        assertion = !web.sellerPages || lib.length cfg.ports.apps == lib.length cfg.ports.appsLocal;
        message = "services.lightning-stream: ports.appsLocal needs one port for each of ports.apps.";
      }
      {
        assertion = !web.enable || hasWizard;
        message = "services.lightning-stream: web.enable needs services.node-wizard (its login guards the page).";
      }
      {
        assertion = !lib.hasInfix "'" loginNeeded;
        message = "services.lightning-stream: the login page text may not contain a single quote (nginx string).";
      }
    ];

    # Docker, not Podman: the compose file needs Compose v2.20+ semantics (depends_on conditions,
    # profiles, bind create_host_path, healthchecks), which the project tests on Docker only.
    virtualisation.docker.enable = true;

    # rpcauth for the app on the image's node; the node reads the file at start
    services.bitcoind = mkIf (rpcGenerated && cfg.node.bitcoindInstance != null) {
      ${cfg.node.bitcoindInstance}.extraConfig = lib.mkAfter ''
        # Lightning Stream's RPC login (services.lightning-stream)
        includeconf=${dir}/node-rpcauth.conf
      '';
    };

    systemd.tmpfiles.rules = [
      "d ${dir} 0711 root root - -"
      "d ${dataDir} 0755 root root - -"
    ];

    networking.firewall.allowedTCPPorts =
      lib.optional (web.enable && web.openFirewall) web.port
      ++ lib.optionals (web.enable && web.openFirewall && web.sellerPages) cfg.ports.apps
      ++ lib.optional (cfg.hashmaker.enable && cfg.hashmaker.openFirewall) 23340;

    systemd.services.lightning-stream-ui-password = mkIf (cfg.ui.passwordFile == null) {
      description = "Lightning Stream: the app's login password";
      wantedBy = [ "multi-user.target" ];
      before = [
        "lightning-stream.service"
        "${webUnit}.service"
      ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = uiPassword;
      };
    };

    # The browser page. Its own user (made at start), no rights but its port; it reads the setup page's
    # certificate and key and the app's password as systemd credentials (in memory, for this unit only).
    systemd.services.${webUnit} = mkIf web.enable {
      description = "Lightning Stream: the app's page over HTTPS, behind the setup page's login";
      wantedBy = [ "multi-user.target" ];
      wants = [ "node-wizard.service" ];
      after = [
        "node-wizard.service"
        "network.target"
      ]
      ++ lib.optional (cfg.ui.passwordFile == null) "lightning-stream-ui-password.service";
      requires = lib.optional (cfg.ui.passwordFile == null) "lightning-stream-ui-password.service";
      restartTriggers = [ nginxConf ];
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = {
        # the setup page makes its certificate at its first start: until then this fails and retries
        LoadCredential = [
          "tls.crt:${web.wizardStateDir}/tls.crt"
          "tls.key:${web.wizardStateDir}/tls.key"
          "ui-password:${uiPasswordSource}"
        ];
        ExecStartPre = "+${webPrepare}";
        ExecStart = "${pkgs.nginx}/bin/nginx -e stderr -p ${webRun} -c ${nginxConf}";
        ExecReload = "${pkgs.coreutils}/bin/kill -HUP $MAINPID";
        Restart = "always";
        RestartSec = 10;
        DynamicUser = true;
        RuntimeDirectory = webUnit;
        RuntimeDirectoryMode = "0700";
        CapabilityBoundingSet = "";
        NoNewPrivileges = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        ProtectProc = "invisible";
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        UMask = "0077";
      };
    };

    # the wallet's 24 words appear after the first boot (nix/lightning-fork makes the wallet): show them then
    systemd.services."${webUnit}-seed" = mkIf (web.enable && web.seedFile != null) {
      description = "Lightning Stream: show the new Lightning wallet's words on the start page";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = pkgs.writeShellScript "lightning-stream-web-seed" ''
          [ -e ${webRun}/seed.txt ] || ${config.systemd.package}/bin/systemctl try-restart ${webUnit}.service
        '';
      };
    };
    systemd.paths."${webUnit}-seed" = mkIf (web.enable && web.seedFile != null) {
      description = "Watch for the Lightning wallet's words";
      wantedBy = [ "multi-user.target" ];
      pathConfig.PathExists = web.seedFile;
    };
    # The relay's and the VPN's ports are published by Docker, which opens them past the NixOS firewall.

    systemd.services.lightning-stream-rpcauth = mkIf rpcGenerated {
      description = "Lightning Stream: the node RPC login";
      wantedBy = [ "multi-user.target" ];
      before = nodeUnits ++ [ "lightning-stream.service" ];
      requiredBy = nodeUnits;
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = rpcauth;
      };
    };

    systemd.services.lightning-stream = {
      description = "Lightning Stream (the project's compose file, pinned images)";
      wantedBy = [ "multi-user.target" ];
      requires = [ "docker.service" ];
      wants = [ "network-online.target" ] ++ nodeUnits ++ lightningUnits;
      after = [
        "docker.service"
        "network-online.target"
      ]
      ++ nodeUnits
      ++ lightningUnits
      ++ lib.optional rpcGenerated "lightning-stream-rpcauth.service"
      ++ lib.optional (cfg.ui.passwordFile == null) "lightning-stream-ui-password.service"
      # nginx holds ports.apps first: an app too old for XBT_UI_APP_BIND_PORTS then leaves them out
      # (logged) instead of taking them from nginx
      ++ lib.optional (web.enable && web.sellerPages) "${webUnit}.service";
      restartTriggers = [
        composeFile
        override
        start
      ];
      environment = {
        HOME = dir;
        DOCKER_CONFIG = "${dir}/.docker";
      };
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = start;
        ExecReload = "${compose} up -d";
        ExecStop = "${compose} down";
        # a pull on a slow line, or a node not up yet: try again
        TimeoutStartSec = "30min";
        Restart = "on-failure";
        RestartSec = 60;
      };
    };

    systemd.services.lightning-stream-node-keys = mkIf (cfg.lightning.adminMacaroon != null) {
      description = "Lightning Stream: the app's narrow macaroons, baked by the Lightning node";
      wantedBy = [ "multi-user.target" ];
      # ordered after the app, not tied to it: with Requires= the path unit's start of this one-shot pulled a start of
      # the app into the transaction, which replaced the stop a system update had queued, so the app kept its old
      # containers. The one-shot needs only Docker: compose brings up what it depends on.
      requires = [ "docker.service" ];
      after = [
        "docker.service"
        "lightning-stream.service"
      ] ++ lightningUnits;
      restartIfChanged = false;
      environment = {
        HOME = dir;
        DOCKER_CONFIG = "${dir}/.docker";
      };
      # skipped at boot until the node has made it; the path unit below starts it then
      unitConfig = {
        ConditionPathExists = cfg.lightning.adminMacaroon;
        StartLimitIntervalSec = 0;
      };
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        StandardInput = "file:${cfg.lightning.adminMacaroon}";
        ExecStart = nodeKeys;
        # a wallet not yet created or unlocked: try again
        Restart = "on-failure";
        RestartSec = 120;
      };
    };

    systemd.paths.lightning-stream-node-keys = mkIf (cfg.lightning.adminMacaroon != null) {
      description = "Make the app's macaroons once the Lightning node's admin macaroon exists";
      wantedBy = [ "multi-user.target" ];
      pathConfig.PathExists = cfg.lightning.adminMacaroon;
    };
  };
}
