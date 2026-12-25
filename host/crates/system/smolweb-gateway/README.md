# smolweb-gateway

Reads public Gemini, Gopher and Micron pages for browsers, which cannot open those connections themselves. It answers in the `page-load` wire format (`mere-pageload`, feature `wire`).

It speaks plain HTTP. For anything but local use, put it behind an HTTPS server on the same machine.

```
smolweb-gateway settings.toml
```

All settings are optional.

| Setting | Default | Meaning |
|---|---|---|
| `listen` | `127.0.0.1:8965` | Address to listen on |
| `client_header` | none | Header in which the HTTPS server puts the client's address. Set it only if that server always overwrites or appends to it; the last address in it is used for the rate limit |
| `allow_private_networks` | `false` | Read pages on this machine and its local network. Leave off for a shared gateway |
| `connections` | 256 | Open connections |
| `reads` | 64 | Reads at once |
| `reads_per_site` | 4 | Reads at once from one host |
| `reads_per_client_per_minute` | 60 | Requests from one client address, or one IPv6 /64 |
| `max_body_bytes` | 4194304 | Largest page; the wire format's own limit is 4 MiB |
| `timeout_seconds` | 20 | Whole read, redirects included |
| `reticulum` | none | IP address and port of a Reticulum TCP interface. Without it, Micron pages are refused |
| `certificates` | 50000 | Pinned certificates; past this the oldest is dropped |

The gateway resolves each address itself, refuses private, loopback, link-local and other special addresses, and connects to the address it checked. This happens again on every redirect. It does not log requests, send a client certificate, or follow a redirect to another protocol.

It pins each site's certificate in memory until it restarts. A changed certificate is reported and the page is not read. The browser sees what the gateway saw, which is not proof of what the site sent. Gopher has no encryption or certificates: the gateway reads its menus, text and searches, and refuses its other item types.

A Micron page is asked for by its NomadNet address, `<32 hexadecimal characters>:/page/index.mu`. The gateway makes a new Reticulum identity for each read, so a node cannot tell two reads apart by it. It reads pages only: it sends no form answers and fetches no files. Reticulum encrypts the page between the node and the gateway.

## Running a public gateway

You need a computer that is always on, a web address that points to it, and ports 80 and 443 open. A small rented server is enough.

1. Build it from a Graphshell checkout: `cargo build --release --manifest-path host/Cargo.toml -p smolweb-gateway`.
2. Put `client_header = "x-forwarded-for"` in `settings.toml` and leave the other settings alone. Keep it running under its own account with no other rights, for example as a systemd service with `DynamicUser=yes` and `Restart=always`.
3. Put an HTTPS server in front. With [Caddy](https://caddyserver.com), which fetches its own certificate and replaces any `X-Forwarded-For` a visitor sends, this is the whole `Caddyfile`:

   ```
   gemini.example.org {
       reverse_proxy 127.0.0.1:8965
   }
   ```

   Leave its request log off, so nobody's reading is recorded.
4. In the extension, add the address to the list of gateways and open a `gemini://` or `gopher://` page. The inspector names the gateway that read it.

To put it in the list every install starts with, add its name, operator and address to `ports/graphshell/web/extension/smolweb-services.toml` in Turnstone. List at least two that different people run, so one can go offline.

The operator can see which public pages a visitor's address asks for, and sites see the gateway's address instead of the visitor's.
