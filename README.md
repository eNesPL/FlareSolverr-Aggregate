# FlareSolverr Aggregate

A simple Docker service that combines multiple Cloudflare challenge solvers behind one FlareSolverr-compatible `/v1` endpoint.

## Supported backends

- [FlareSolverr](https://github.com/FlareSolverr/FlareSolverr) — native FlareSolverr API.
- [Byparr](https://github.com/ThePhaseless/Byparr) — native FlareSolverr API.
- [Trawl](https://github.com/germondai/trawl) — native FlareSolverr API.
- [Solverr](https://github.com/unseensnick/Solverr) — native FlareSolverr API, with Chromium/Camoufox fallback.
- [Momentarr](https://github.com/drumandbytes/momentarr) — native FlareSolverr-compatible caching and request-serialization proxy. The recommended Compose stack places it in front of Solverr.
- [CloudflareBypassForScraping](https://github.com/sarperavci/CloudflareBypassForScraping) — integrated through an adapter for `request.get`, combining its `/html` and `/cookies` endpoints. Session commands and non-GET FlareSolverr commands are not supported by this adapter.
- [FlareSolverr-Go](https://github.com/Rorqualx/flaresolverr-go) — independent Go implementation of the FlareSolverr API, configured as a standard `/v1` backend.
- [cf-solver](https://github.com/North-web-dev/cf-solver) — local TLS/HTTP2 fingerprinting plus Camoufox browser fallback. Integrated through an adapter for `request.get` and `request.post`; session commands are not supported.

## Fallback and response validation

The aggregate does **not** treat an HTTP 200 from a solver, or merely `status: "ok"`, as proof that Cloudflare was bypassed. Every backend response passes through a shared validator before it is returned to the caller.

The validator checks that:

- the FlareSolverr envelope has `status: "ok"` and a `solution` object;
- the solution contains a numeric target HTTP status and non-empty HTML;
- target HTTP 403 and 429 responses are rejected as blocks, and 5xx responses are rejected as server errors;
- strong Cloudflare/CAPTCHA challenge markers are absent (for example, the Cloudflare challenge platform script or the "Just a moment..." interstitial).

A normal target 404 is allowed because it can be a genuine page returned by the website. Generic words such as `captcha` or `cloudflare` on their own do not cause rejection, to avoid false positives on ordinary content.

When a backend fails or returns a page that fails validation, the aggregate tries the next backend. It returns the first **validated** page; if all backends fail validation, the aggregate returns an error instead of passing a challenge page to the caller. The request's `maxTimeout` is a shared budget for all attempts, not a separate full timeout for every backend.

Backend order is adaptive per target hostname. Momentarr is first by default when configured, preserving its cache/serialization role. The aggregate records only per-hostname success/failure counters in memory and prefers backends with a better observed success ratio on subsequent requests to that hostname. This history resets when the aggregate restarts; it does not persist URLs, cookies, HTML or request bodies. Ties retain the configured order.

Session commands are still forwarded to the first configured backend. The recommended stack keeps Momentarr first; do not set `SOLVERR_URL` alongside `MOMENTARR_URL` unless you intentionally want direct Solverr requests that bypass Momentarr.

## Installation

The recommended setup is Docker Compose. The supplied `compose.yaml` builds this fork's aggregate image and the cf-solver service locally, and starts FlareSolverr, Byparr, Trawl, Solverr, Momentarr, CloudflareBypassForScraping, FlareSolverr-Go, cf-solver, and the aggregate:

```sh
docker compose up -d --build
```

The aggregate is available at `http://localhost:8191/v1`. Point Prowlarr or another FlareSolverr-compatible client at that URL.

Pre-built images from the upstream project are published to the GitHub Container Registry at
[`ghcr.io/ggjorven/flaresolverr-aggregate`](https://github.com/Ggjorven/FlareSolverr-Aggregate/pkgs/container/flaresolverr-aggregate).
Those upstream images do not contain the changes in this fork; use the local Compose build above or publish this fork's own image.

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
| `FLARESOLVERR_GO_URL` | FlareSolverr-Go endpoint, normally ending in `/v1`. |
| `CF_SOLVER_URL` | cf-solver base URL, without a path suffix (for example `http://cf-solver:8000`). |
| `CF_SOLVER_API_KEY` | Optional API key sent as `X-API-Key` to cf-solver. |
| `CF_SOLVER_PROXY` | Optional default outbound proxy URL for cf-solver. A request-level FlareSolverr proxy takes precedence. |

Other settings:

| Variable | Default | Description |
|---|---:|---|
| `PUID` | `1000` | Runtime user ID. |
| `PGID` | `1000` | Runtime group ID. |
| `TZ` | `UTC` | Container timezone. |
| `LOG_LEVEL` | `info` | Log verbosity: `debug`, `info`, `warning`, or `error`. |
| `PORT` | `8191` | Aggregate API port. |

### cf-solver adapter limitations

The adapter translates FlareSolverr `request.get` and `request.post` commands into the upstream `POST /solve` API. It forwards request headers and proxy settings, and maps the returned HTML, cookies, status and user-agent into a FlareSolverr-shaped response. It does not support FlareSolverr `sessions.*` commands or other request methods.

The upstream cf-solver repository does not currently provide a Docker image. The included `docker/cf-solver/Dockerfile` builds a small service image from its GitHub source, installs its Python dependencies and fetches the Camoufox browser. The service can be protected with `API_KEY`; configure the same value as `CF_SOLVER_API_KEY` on the aggregate. If your target requires an outbound proxy, set `CF_SOLVER_PROXY` or pass a proxy in the FlareSolverr request. The browser and HTTP client must use the same proxy because Cloudflare clearance is bound to the egress IP and user-agent.

### FlareSolverr-Go

FlareSolverr-Go implements the standard FlareSolverr API and is registered as a normal backend. The supplied Compose service uses a browser pool of two instances and a 300-second maximum timeout. Its cookie expiry field is named `expires` rather than Python FlareSolverr's `expiry`; clients that inspect cookie expiry should accept either name.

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
