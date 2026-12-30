# Self-host on a local machine or VPS

You own the server, domain, data, credentials and backups. There is no shared
hosted account or central Lowkye service. The application is experimental.

## Native Linux server

1. Get a reviewed source release. Check its version and SHA-256 against the release
   record. Read SECURITY.md and E2EE.md. Do not copy somebody else's data directory.
2. Install stable Rust, a C compiler, pkg-config and CA certificates. Use a separate
   operating-system account for the service. Source builds need internet access.
3. Build and initialize from the source directory:

```bash
bash scripts/build-ui.sh
cargo build --locked --release -p lowkye
umask 077
./target/release/lowkye init --data ./data --origin https://chat.example.com --owner-name Owner
./target/release/lowkye serve --data ./data --bind 127.0.0.1:8080
```

Replace the example domain. The origin must exactly match the public HTTPS origin.
Run these commands as the service account. Put the binary under a service manager
for regular operation; use absolute data paths and private directory permissions.
Keep the data directory writable by that account only.

4. Put an HTTPS reverse proxy in front of 127.0.0.1:8080. Caddyfile is an example.
   Expose only HTTPS/HTTP as needed by your proxy; do not expose the application
   port directly. If forwarding client IP headers, configure LOWKYE_PROXY_IP to
   trust only your real proxy. Do not trust arbitrary forwarded headers.
5. Privately read data/owner-link.txt and enroll the two host browsers. This file
   contains a credential. Do not paste it into issues, logs or online URL tools.
6. Pair host keys, enable E2EE, then issue guest links. Test with disposable messages
   first. See HOST_RECOVERY.md before clearing browser data.

For local testing, use a local HTTPS reverse proxy and a hostname trusted by the
browser. The secure session cookie and WebCrypto need a secure context; plain
HTTP at a LAN IP is not the supported deployment path.

## Other deployment choices

README.md has Docker Compose commands; CLOUDFLARE.md has the Worker adapter guide.
Docker execution and ARM64 runtime support have not been certified by this review.
Do not present an untested container example as a one-click supported appliance.
Every cloud deployment needs new resources and fresh credentials.

## Update, backup and remove

Keep a private record of the running source SHA and data/key format. Read the
release notes before updating. Test a candidate on a disposable instance first.
Back up the private data and control/key files together, restrict backup access,
and test restore offline. Server backups do not recreate lost browser E2EE keys.
Never publish backups or runtime configuration alongside source.

Host pause keeps the data and server online. Stop the service/reverse proxy to
stop serving requests. Reset and Destroy cannot remove recipient copies or
provider backups; read IMPLEMENTATION.md. Follow RELEASING.md for hotfixes and
rollback compatibility. Do not restore an old database casually: it can revive
revoked sessions and old grants.
