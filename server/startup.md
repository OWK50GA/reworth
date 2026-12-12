# Phase 6, Step 2: production composition and worker lifecycle

`main` now constructs and starts the real trade/payment stack. This enables
automatic processing of queued trades whenever the server starts. There is no
in-memory payment fallback and startup does not automatically generate secrets.

## Startup order

1. Parse configuration and validate worker timing/concurrency.
2. Load the dedicated settlement key and optional RPC bearer token from files.
3. Connect PostgreSQL, apply migrations, and connect/ping Redis.
4. Construct `FiberPaymentRail` and check its key and node endpoint against all
   persisted Fiber payment hashes. A mismatch stops startup before any worker.
5. Construct `PostgresTradeRepository` and `TradeService`; expose the service as
   `AppState.trades` and through Axum `FromRef` for later handlers.
6. Build the router and bind HTTP before spawning the configured workers.
7. Start workers and supervise HTTP, OS shutdown signals, and unexpected worker
   exits together.

The composition code lives in `src/runtime.rs`, with startup orchestration in
`src/main.rs`. Phase 6 Steps 3–4 now mount the listing and purchase HTTP routes;
see [Marketplace API contract](marketplace-api.md). Startup does not validate live
Fiber liquidity or route availability.
Existing readiness checks still test PostgreSQL and Redis, not Fiber payments.

## Configuration and secrets

| Variable | Default / meaning |
| --- | --- |
| `FIBER_SETTLEMENT_KEY_FILE` | `.secrets/fiber_settlement_key`; required existing key file |
| `FIBER_AUTH_TOKEN_FILE` | Optional token for an authenticated RPC proxy |
| `FIBER_RPC_TIMEOUT_SECONDS` | `10`; timeout for one HTTP RPC |
| `WORKER_CONCURRENCY` | `4`; allowed range 1–16 |
| `WORKER_LEASE_SECONDS` | `60`; at least `4 * FIBER_RPC_TIMEOUT_SECONDS + 10` |
| `WORKER_SHUTDOWN_TIMEOUT_SECONDS` | `60`; grace period for HTTP and workers |
| `OUTBOX_POLL_INTERVAL_MS` | `1000`; how often each worker checks for work |
| `FIBER_POLL_INTERVAL_MS` | `1000`; delay before retry/reconciliation |
| `RESERVATION_TTL_SECONDS` | `900`; existing reservation policy |

Durations must be positive and fit in signed milliseconds. The lease allowance
covers the adapter's multi-RPC operations, service readback, and a database
margin. It reduces duplicate execution but does not replace idempotency.
`FIBER_PAYMENT_TIMEOUT_SECONDS` is not used as an HTTP timeout; the current
recipient-side adapter does not initiate outgoing payments.

Key files contain exactly 64 hexadecimal characters representing a nonzero
32-byte random key, with optional surrounding whitespace/newline. On Unix,
secret files must have no group/other permissions (for example, mode 600).
Files must be regular, readable UTF-8 and at most 4096 bytes. Errors identify
the setting, not secret contents. The secret holder has no Debug implementation.

For a NEW installation with no previous settlement key, create one locally:

```bash
mkdir -p .secrets
(umask 077; set -o noclobber; openssl rand -hex 32 > .secrets/fiber_settlement_key)
```

The command refuses to overwrite an existing file. If a deployment has already
created Fiber payment intents, restore its existing key instead of generating
another. Back it up with the node/database state. Keep it separate from
`JWT_ACCESS_SECRET` and the previously reserved `REWORTH_MASTER_KEY_FILE`.
Key/endpoint rotation requires an explicit migration; do not edit stored hashes
to bypass the binding check. The private `.env` and production secret files were
not changed by this implementation.

An optional auth-token file contains one nonempty header-safe bearer token. This
supports a protected RPC proxy; it does not enable authentication on a Fiber
node by itself. The adapter still rejects credentials embedded in the RPC URL.

## Shutdown and recovery

SIGINT/SIGTERM, an HTTP server exit, or an unexpected worker exit initiate the
same shutdown path. HTTP stops accepting new connections and workers stop
claiming further jobs. Active worker ticks may finish within the configured
grace period. Worker and HTTP drain run concurrently under their deadlines.

If workers exceed the deadline, their tasks are aborted and joined. Their
durable jobs remain recoverable after lease expiry. An interrupted external
request might have succeeded: the existing stable payment IDs and reconciliation
logic resolve that uncertainty on restart. This is not cancellation of a
payment. Forced drain failure returns a process error rather than reporting a
clean shutdown. Pool closing has an additional five-second limit.

The supervisor detects worker panics/early exits and shuts down the server
rather than silently leaving it running with missing workers. Ordinary RPC/DB
errors remain retryable work as implemented by `TradeService`. Poll intervals
skip missed timer ticks to avoid catch-up bursts after slow operations.

## Tests

Validated on 2026-12-12: all 52 tests passed, including six new runtime unit
tests and two new production-composition/worker tests using real PostgreSQL
and a fake Fiber endpoint. Rust/Cargo 1.95.0, PostgreSQL 16.15. Existing
health/config warnings remain. The application database and private `.env`
were untouched. The actual application process was not launched against live
Fiber; funded-node validation is still pending.

Runtime unit tests cover stable secret loading, malformed/missing/private-file
checks, duration bounds, graceful drain, forced drain, and worker-panic
supervision. Integration tests reuse the fake Fiber HTTP server with real
PostgreSQL: the production constructor rejects changed keys/endpoints without
making RPCs, and the production workers resume an existing purchase across a
runtime restart and complete it exactly once at the ownership layer.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --all-targets -- --include-ignored
```

Use a disposable database with schema-creation privileges. Database tests create
isolated schemas; Fiber calls go to a fake HTTP server. Tests do not send live
payments or establish testnet/mainnet readiness. The real funded-node payment
validation remains outstanding. No new dependencies or migrations were added.
