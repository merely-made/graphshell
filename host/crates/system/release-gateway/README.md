# release-gateway

Serves site releases a holder keeps to ordinary browsers, as HTML over HTTP.

A `Shelf` takes a log's editions and the snapshot its newest edition names. It
checks both against the log's key and against what it has seen of that log
before, writes the pages as HTML and puts them up. A release that fails any
check changes nothing, so the last good one stays.

| Path | What it is |
| --- | --- |
| `/<log>/`, `/<log>/<page>.html` | the pages |
| `/<log>/release.json` | which release this is, when it was checked and against what |
| `/<log>/editions.bin`, `/<log>/snapshot.json` | the evidence, for a reader that checks for itself |
| `/gateway.json` | which route this is, and who sees what on it |
| `/` | the front log, if one is set |

Only `GET` and `HEAD` are answered. Pages run no scripts and load nothing from
elsewhere. A browser trusts this gateway: every page says the gateway did the
checking and the browser did not. Micron sites have no HTML writer and are not
served.

## Who sees what

| | Onion | I2P | Clearnet |
| --- | --- | --- | --- |
| This gateway | which pages are read and when, not by which address | which pages are read and when, and the reader's I2P destination, not their IP address | the reader's address, which pages and when |
| The reader's network | that they use Tor, and how much | that they use I2P, how much, and HTTPS reseeds on first start | this gateway's address, and the pages too without HTTPS |
| First relay or tunnel hop | the reader's address, not the site | the reader's IP address, not the destination or page | |
| The publisher | nothing about the reader | nothing about the reader | nothing about the reader |

The gateway speaks plain HTTP. Put an HTTPS server in front of it for the
clearnet. It listens on this machine only, unless its settings say `public`.
