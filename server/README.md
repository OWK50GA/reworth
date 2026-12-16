# Reworth server

The server is the Rust/Axum backend for the Reworth personal-entitlement resale
MVP. It uses PostgreSQL for durable ownership and workflow state, Redis for
request rate limiting, and Fiber for recipient-side hold-payment settlement.

The current HTTP surface is documented in:

- [Authentication API](authentication.md)
- [Marketplace and checkout API](marketplace-api.md)
- [Redemption API](redemption-api.md)
- [Startup and worker lifecycle](startup.md)
- [Fiber adapter](fiber-adapter.md)
- [Trade service recovery](trade-service.md)
- [Guest checkout security](security.md)

The API is coordinator-assisted. PostgreSQL ownership updates and Fiber payment
settlement are separate systems; the recovery worker reconciles their boundary.
The server does not claim a trustless atomic exchange.

## Local prerequisites

- Rust/Cargo 1.95 or compatible stable toolchain.
- PostgreSQL 16 or compatible PostgreSQL.
- Redis.
- A Fiber node with a reachable JSON-RPC endpoint for real payments.
- A second funded Fiber node or wallet to pay invoices during live validation.

Create the database and Redis configuration in a private `.env`. Start with
`.env.example`; never commit passwords, JWT secrets, or Fiber settlement keys.

Create a new settlement key only for a deployment with no existing Fiber payment
intents:

```bash
mkdir -p .secrets
(umask 077; set -o noclobber; openssl rand -hex 32 > .secrets/fiber_settlement_key)
```

For an existing deployment, restore the original key. Replacing it can make
outstanding hold invoices impossible to settle. The application refuses to
start when the key is missing, malformed, or inconsistent with persisted intents.

## Run

```bash
cargo run
```

Startup applies SQLx migrations, verifies dependencies, constructs the real
Fiber adapter, binds HTTP, and starts the recovery workers. It does not create a
simulated payment rail or generate a fallback key.

Health endpoints:

```text
GET /health
GET /health/ready
GET /api-docs
GET /openapi.json
```

`/health/ready` checks PostgreSQL and Redis. It does not prove that Fiber has
channels, liquidity, or a working route to a payer.

## API smoke test

Register and save the returned token:

```bash
curl -sS -X POST http://127.0.0.1:3001/v1/auth/register \
  -H 'content-type: application/json' \
  -d '{"email":"alice@example.com","password":"a sufficiently long password"}'
```

List public inventory:

```bash
curl -sS http://127.0.0.1:3001/v1/listings
```

The demo entitlement must be provisioned through a controlled database/setup
process before a user can list it. There is deliberately no public endpoint that
invents ownership. Create listings and trades with a fresh UUID `Idempotency-Key`
and reuse the same key/body if a request times out. Poll the returned `Location`
for asynchronous checkout progress.

Real Fiber validation requires a funded payer. Reworth creates the invoice and
settles a received hold; it does not fund a buyer wallet, initiate a payer-side
payment, convert fiat, or pay out a seller. See [Fiber adapter](fiber-adapter.md)
for the exact live validation still outstanding.

## Seed staging Offers

For frontend development, seed repeatable public Offers after the database
migrations have run. The script creates the required entitlement, credential,
listing, unit-based Pass, Offer metadata, and optional media rows; it does not
create trades or payment state. Media rows reference controlled object keys;
set `SEED_MEDIA=false` when the staging bucket is not populated yet.

From the repository root, with the Neon staging URL:

```bash
NODE_ENV=staging DATABASE_URL='postgresql://…?sslmode=require' ./server/scripts/seed-offers.sh
```

The seed script requires migrations `0017_offer_contract` and
`0018_offer_media`. If the database predates those migrations, apply them with
SQLx before seeding. The subshell keeps the command at the repository root:

```bash
(cd server && DATABASE_URL='postgresql://…?sslmode=require' sqlx migrate run --source src/db/migrations)
NODE_ENV=staging DATABASE_URL='postgresql://…?sslmode=require' ./server/scripts/seed-offers.sh
```

Set `SEED_COUNT` to choose between 1 and 100 Offers. The script refuses
`NODE_ENV=production` unless `ALLOW_PRODUCTION_SEED=true` is explicitly set.
When `SEED_MEDIA=true`, the script requires the AWS CLI and Neon S3 variables
`MEDIA_BUCKET`, `AWS_ENDPOINT_URL_S3`, `AWS_ACCESS_KEY_ID`,
`AWS_SECRET_ACCESS_KEY`, and `AWS_REGION`. It generates deterministic SVG cover
images, uploads them to the bucket, and then inserts matching media rows. The
default object prefix is `offers`, producing keys such as
`offers/<listing-id>/cover.svg`; set `MEDIA_OBJECT_PREFIX` for another prefix.
`MEDIA_PUBLIC_BASE_URL` may be omitted from the script environment and defaults
to the Neon endpoint plus bucket, but the running server still needs that value
configured to resolve media URLs. `SEED_MEDIA=false` only skips new media
writes; it does not remove rows created by an earlier run.
To remove only the seeded media rows from the default prefix, run this scoped
cleanup after replacing the database URL:

```bash
psql 'postgresql://…?sslmode=require' -v ON_ERROR_STOP=1 <<'SQL'
DELETE FROM offer_media AS media
USING listings AS listing, users AS seed_user
WHERE media.listing_id = listing.id
  AND listing.seller_id = seed_user.id
  AND seed_user.email = 'frontend-seed-seller@reworth.local'
  AND media.object_key LIKE 'offers/%';
SQL
```

Use the configured `MEDIA_OBJECT_PREFIX` in place of `offers/` when a custom
prefix was used. This prevents responses from exposing URLs for deleted or
never-uploaded seed objects when `MEDIA_PUBLIC_BASE_URL` is configured.

## Verification

The normal local suite does not require a running database:

```bash
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo fmt --check
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --all-targets
```

Integration tests use a disposable PostgreSQL database. The test role must be
able to create schemas; each test creates an isolated schema and removes it on
success:

```bash
export TEST_DATABASE_URL='postgresql://reworth:reworth@127.0.0.1:5432/reworth_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked \
  --all-targets -- --include-ignored
```

These tests use fake Fiber HTTP endpoints or explicit simulated payment rails.
They verify retries, concurrency, rollback, authentication, API visibility,
redemption, worker recovery, and shutdown. They do not establish live Fiber
compatibility or move funds.

## Scope boundaries

Implemented: accounts, authenticated listing/checkout/cancellation, PostgreSQL
ownership and credentials, owner-controlled redemption, Fiber recipient-side
hold invoices, recovery workers, and OpenAPI documentation.

Deferred: merchant organization/operator authorization, external merchant APIs,
customer-facing redemption codes, fiat funding, seller payouts, CKB entitlement
Cells, partial transfers, and live funded-node validation of this exact adapter.
