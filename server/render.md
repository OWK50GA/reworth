# Render deployment

Use the server directory as the Render service root, or adjust the paths in the
commands below if the service root is the repository root.

Build command:

```bash
cargo build --release --locked
```

Start command:

```bash
./scripts/render-start.sh
```

The startup script accepts Render's connection URLs and translates them into the
discrete variables used by the Rust configuration:

- `DATABASE_URL` → `DATABASE_HOST`, `DATABASE_PORT`, `DATABASE_USER`,
  `DATABASE_PASSWORD`, `DATABASE_NAME`, and `DATABASE_SSL`.
- `REDIS_URL`/`REDISS_URL` → `REDIS_HOST`, `REDIS_PORT`, `REDIS_PASSWORD`, and
  `REDIS_TLS`.

Direct variables already present in the environment are preserved. The script
requires database credentials, Redis host, and a `JWT_ACCESS_SECRET` of at least
32 bytes. Render supplies `PORT`; the server uses it automatically.

## Required Render secrets

Set these in the Render dashboard or secret-group configuration:

```text
DATABASE_URL=<Render PostgreSQL internal connection URL>
REDIS_URL=<Render Redis connection URL>
JWT_ACCESS_SECRET=<random value of at least 32 bytes>
FIBER_SETTLEMENT_KEY=<64 hexadecimal characters>
FIBER_RPC_URL=<reachable Fiber JSON-RPC URL>
```

Do not set `FIBER_SETTLEMENT_KEY_FILE` to the local `.secrets` path in Render
unless you have a specific persistent path. The startup script supplies a
private temporary path automatically and materializes `FIBER_SETTLEMENT_KEY`
there on every boot.

Generate the two application secrets once, outside the deployment logs:

```bash
openssl rand -hex 32  # JWT_ACCESS_SECRET
openssl rand -hex 32  # FIBER_SETTLEMENT_KEY
```

Keep `FIBER_SETTLEMENT_KEY` stable forever for the payment-intent data it
protects. Render's filesystem is not the source of truth; the dashboard secret
is. The script writes that value to a private temporary file on each boot. It
refuses to silently generate a replacement key. `ALLOW_EPHEMERAL_FIBER_KEY=true`
exists only for disposable local environments and must not be set on Render.

Optional settings include `FIBER_CURRENCY`, `FIBER_AUTH_TOKEN`,
`FIBER_INVOICE_EXPIRY_SECONDS`, `FIBER_FINAL_EXPIRY_DELTA_MS`, worker settings,
`CORS_ORIGIN`, and `DATABASE_CA_CERT_FILE`. The current PostgreSQL connector
uses hostname-verifying TLS when `DATABASE_SSL=true`.

## Health check

Configure Render's health check path as:

```text
/health/ready
```

`/health` is a liveness check. `/health/ready` checks PostgreSQL and Redis. It
does not prove Fiber liquidity or that a payer can route a payment.

## Important deployment boundary

This deploys the backend process and its recovery worker. It does not provide a
Fiber node, LSP liquidity, buyer wallet funding, fiat conversion, seller
payouts, or a merchant API. A reachable funded Fiber node is still required for
real payment settlement.
