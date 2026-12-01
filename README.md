# FlareSolverr Aggregate

A simple Docker service that combines multiple Cloudflare challenge solvers behind one FlareSolverr-compatible `/v1` endpoint.

## Supported backends

- [FlareSolverr](https://github.com/FlareSolverr/FlareSolverr) — native FlareSolverr API.
- [Byparr](https://github.com/ThePhaseless/Byparr) — native FlareSolverr API.
- [Trawl](https://github.com/germondai/trawl) — native FlareSolverr API.
- [Solverr](https://github.com/unseensnick/Solverr) — native FlareSolverr API, with Chromium/Camoufox fallback.
- [Momentarr](https://github.com/drumandbytes/momentarr) — native FlareSolverr-compatible caching and request-serialization proxy. The recommended Compose stack places it in front of Solverr.
- [CloudflareBypassForScraping](https://github.com/sarperavci/CloudflareBypassForScraping) — integrated through an adapter for `request.get`, combining its `/html` and `/cookies` endpoints. Session commands and non-GET FlareSolverr commands are not supported by this adapter.

The aggregate races enabled backends for `request.*` commands and returns the first successful result. Session commands are forwarded to the first configured backend. For that reason, the recommended stack keeps Momentarr as the Solverr-facing backend; setting `SOLVERR_URL` as well makes Solverr race Momentarr directly and can bypass Momentarr's cache.

## Installation

Pre-built images from the upstream project are published to the GitHub Container Registry at
[`ghcr.io/ggjorven/flaresolverr-aggregate`](https://github.com/Ggjorven/FlareSolverr-Aggregate/pkgs/container/flaresolverr-aggregate).
Available tags include `latest`, `nightly`, and version tags. If you are building this fork, build the image from this repository's Dockerfile and use your own image tag.

The recommended setup is Docker Compose. The complete `compose.yaml` in this repository starts FlareSolverr, Byparr, Trawl, Solverr, Momentarr, CloudflareBypassForScraping, and the aggregate:

```sh
docker compose up -d
```

The aggregate is available at `http://localhost:8191/v1`. Point Prowlarr or another FlareSolverr-compatible client at that URL.

## Configuration

All backends are optional. Set one or more of these environment variables on the aggregate container:

| Variable | Description |
|---|---|
| `FLARESOLVERR_URL` | FlareSolverr endpoint, normally ending in `/v1`. |
| `BYPARR_URL` | Byparr endpoint, normally ending in `/v1`. |
| `TRAWL_URL` | Trawl endpoint, normally ending in `/v1`. |
| `SOLVERR_URL` | Solverr endpoint, normally ending in `/v1`. |
| `MOMENTARR_URL` | Momentarr endpoint, normally ending in `/v1`. |
| `CLOUDFLARE_BYPASS_URL` | CloudflareBypassForScraping base URL, without a path suffix (for example `http://cloudflare-bypass:8000`). |

Other settings:

| Variable | Default | Description |
|---|---:|---|
| `PUID` | `1000` | Runtime user ID. |
| `PGID` | `1000` | Runtime group ID. |
| `TZ` | `UTC` | Container timezone. |
| `LOG_LEVEL` | `info` | Log verbosity: `debug`, `info`, `warning`, or `error`. |
| `PORT` | `8191` | Aggregate API port. |

### CloudflareBypassForScraping adapter limitations

The adapter uses the upstream `/html?url=...` and `/cookies?url=...` endpoints and wraps their output in a FlareSolverr-shaped response. It currently handles `request.get` only. Other request commands and `sessions.*` commands return an error from this backend, allowing another enabled backend to handle the request. The upstream service's cookie cache is enabled in the supplied Compose configuration.

### Solverr and Momentarr

Solverr implements the FlareSolverr `/v1` API and can be used directly by setting `SOLVERR_URL`. Momentarr also implements that API and can sit in front of any compatible solver using `BACKEND_URL`. The supplied Compose configuration runs Solverr behind Momentarr so repeat requests can reuse clearance cookies and concurrent requests are serialized.

To test Solverr directly, set `SOLVERR_URL=http://solverr:8191/v1` on the aggregate. Be aware that the aggregate races enabled solvers, so enabling both `SOLVERR_URL` and `MOMENTARR_URL` can cause requests to reach Solverr without passing through Momentarr.

## Usage

The public API remains FlareSolverr-compatible. For example:

```sh
curl -sS http://localhost:8191/v1 \
  -H 'Content-Type: application/json' \
  -d '{"cmd":"request.get","url":"https://example.com","maxTimeout":60000}'
```

See the [FlareSolverr command reference](https://github.com/FlareSolverr/FlareSolverr#commands) for the standard request format.

## License

This repository's aggregate code is licensed under the MIT License. The external solver containers retain their own licenses and are not bundled into this repository's source.
