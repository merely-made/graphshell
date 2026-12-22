# smolweb-gateway

Reads public Gemini pages for browsers, which cannot open Gemini connections themselves. It answers in the `page-load` wire format (`mere-pageload`, feature `wire`).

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
| `certificates` | 50000 | Pinned certificates; past this the oldest is dropped |

The gateway resolves each address itself, refuses private, loopback, link-local and other special addresses, and connects to the address it checked. This happens again on every redirect. It does not log requests, send a client certificate, or follow a redirect to another protocol.

It pins each site's certificate in memory until it restarts. A changed certificate is reported and the page is not read. The browser sees what the gateway saw, which is not proof of what the site sent.
