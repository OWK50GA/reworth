# Phase 5: purchase service and recovery

Phase 5 can be implemented against the ports before live Phase 4 validation.
The live Fiber test remains a release/demo gate for real payment claims. This
service's tests use real PostgreSQL with explicitly simulated payments; they do
not establish live Fiber compatibility, merchant transfer authority, fiat
funding, or seller payouts.

## Components

- `src/trade.rs`: application types, `TradeRepository` transaction boundary,
  `TradeService`, single-job `tick`, and an explicit polling worker `run`.
- `src/adapters/postgres_trade.rs`: PostgreSQL repository for listing creation,
  price snapshots, reservation, durable jobs, decisions and completion.
- `0004_trade_workflow.sql`: `listings` and `trade_workflows`. Reuses `trades`,
  credentials and the existing `outbox_events` rather than a separate queue.
- `PostgresStore`: direct release/transfer now rejects managed workflow trades;
  their updates must go through the payment-aware workflow transaction.

This slice is for entitlements Reworth is already authorized to manage. Creating
a listing does not verify an unrelated merchant's subscription or revoke access
in an external system. The existing one-transfer lifecycle is retained.

## Purchase sequence

1. `publish` checks current ownership and creates an immutable listing with a
   native-CKB integer price and expiry. No repricing/relisting API is added.
2. `purchase` receives a trade ID as its retry key, listing ID, authenticated
   buyer identity and expected quote. It compares the quote, locks the entitlement
   and listing, snapshots price, reserves ownership, allocates a stable payment
   ID, and inserts `reconcile_trade` work in one database transaction. No RPC is
   made inside this transaction.
3. A worker leases the outbox job and creates the invoice through `PaymentRail`.
   A lost response leaves the same ID queued for retry, not a new invoice intent.
4. The worker polls invoice state. Matching ID, trade and amount are mandatory;
   a previously observed payment-request string must also match.
5. On Received, the repository rechecks the reservation/owner and atomically
   decides `settling` or `cancelling`. Cancellation requests and expired
   reservations choose cancellation if no settlement decision has already won.
6. A settling worker asks the rail to settle and observes its result. Received
   remains pending. Only Settled advances to `completing`.
7. Completion changes ownership, revokes old credentials, issues the buyer
   credential, marks the listing/trade/workflow completed, creates the transfer
   outbox event, and acknowledges reconciliation work in one transaction.

Workflow phases are `creating`, `waiting`, `settling`, `completing`, `completed`,
`cancelling`, and `cancelled`. They are explicit coordinator phases, separate
from the older domain sketches and the reservation record's status.

## Failure and cancellation rules

- `unresolved` records a failed attempt without discarding its durable phase.
  Unknown outcomes never make the entitlement available to another buyer.
- Reservation TTL is bounded by listing expiry. TTL requests cancellation; it
  does not prove held funds have been released. Only observed Cancelled/Expired
  permits the release transaction.
- After the settlement decision, cancellation requests return Conflict. A
  reservation deadline cannot reverse that decision or trigger a second buyer.
- A Paid observation wins even if cancellation was requested earlier: fulfil
  that paid trade instead of releasing it for another buyer.
- Cancellation before invoice creation still resolves/creates the same intent
  and cancels it. This closes an ambiguous-create window safely.
- Cancellation returns an intent flag, not confirmation that funds are released.
- Completion failures preserve `completing` and retry only the database transfer;
  they do not create another payment or intentionally charge again.
- Leases use database time and `FOR UPDATE SKIP LOCKED`. A crashed worker's job
  becomes reclaimable. Lease tokens reject stale writes. External operations
  can repeat after lease expiry, so rails must honor their idempotency contracts.
- Ownership mutations lock entitlement before workflow; network calls run outside
  SQL transactions. Late errors cannot overwrite a replacement worker's lease.
- Polling uses configurable delays. Keep the lease longer than normal adapter
  request/readback time. Operational backoff/metrics and alerts remain Phase 7.

The `reconcile_trade` outbox event is marked published when the durable job is
finished; here that field means acknowledged/processed. The separate
`entitlement_transferred` event remains unpublished for later notification
dispatch. No external notification is sent by this service.

## Composition

The service accepts replaceable repository and payment implementations. Example
composition after migrations and construction of the real Fiber adapter:

```rust
use std::{sync::Arc, time::Duration};
use server::{adapters::postgres_trade::PostgresTradeRepository, trade::TradeService};

let repository = Arc::new(PostgresTradeRepository::new(pool.clone()));
let service = Arc::new(TradeService::new(
    repository,
    payment_rail, // Arc<dyn PaymentRail>; real Fiber adapter for deployment
    Duration::from_secs(config.reservation_ttl_seconds),
    Duration::from_millis(config.fiber_poll_interval_ms),
    Duration::from_secs(60),
)?);
let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
let worker_service = service.clone();
let worker = tokio::spawn(async move {
    worker_service.run(Duration::from_millis(500), shutdown_rx).await
});
// At shutdown: shutdown_tx.send(true)?; worker.await??;
```

Each worker processes one job per tick. Multiple workers can share the repository
and claim independent jobs. `run` allows an in-progress tick to finish before
honoring shutdown; payment adapters must have bounded request timeouts.

Handlers must take seller/buyer IDs from authenticated context, not trust IDs
from a request body. `get` permits only seller/buyer; `cancel` permits only the
buyer. HTTP authentication and route mapping remain Phase 6. This phase exports
the service/worker; it does not silently start live payment processing in main
or use simulated payments in AppState. Secret loading and startup composition
must be wired explicitly for the live validation/API integration.

## Validation results

On 2026-12-10, 12 workflow tests passed using real PostgreSQL with simulated
payments. Six PostgreSQL adapter tests, five fake-Fiber HTTP contract tests,
and 15 library/memory tests also passed (38 total). Rust/Cargo 1.95.0 and
PostgreSQL 16.15 were used. No dependencies were added in Phase 5. Existing
health/config warnings remain. The configured app database was not modified;
testing used a disposable Unix-socket PostgreSQL instance.

## Reproduce tests

Use a disposable PostgreSQL database whose role can create schemas. Each test
uses a unique schema and removes it on success. Failure can leave a schema for
debugging. Offline commands require cached dependencies.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test trade_workflow --test postgres_store --test fiber_adapter -- --ignored
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --lib --test phase2
```

Workflow tests model crashes by abandoning claimed work and expiring its lease,
then reconstructing the service. They do not kill PostgreSQL or a Fiber node.
Coverage includes competing buyers, quote/identity checks, duplicate retries,
lost create/settlement responses, paid-before-observation crash, cancellation
races, timeout handling, stale lease rejection, mismatched invoices, and forced
transaction failures both at purchase creation and after payment settlement.

## Remaining validation

Run the real Fiber adapter with two funded nodes: purchase, pay the invoice,
observe Received, settle, and verify both buyer payment Success and entitlement
ownership. Then validate cancellation and service restart recovery with that
same setup. SHA256 compatibility for the new adapter has not been established
by a live payment in this work. This remains a coordinator-assisted exchange;
the service cannot make Fiber and PostgreSQL a single atomic transaction.
