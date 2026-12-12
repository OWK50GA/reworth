# Reworth Backend Implementation Plan

## Working rule

Build one replaceable unit at a time. Domain code must not depend on Axum, SQLx, Redis, or Fiber RPC types. Adapters implement ports; application services coordinate them.

## Phase 1: domain contracts — current slice

- Define entitlement, trade, and payment states.
- Encode valid transitions as methods.
- Add tests for valid and invalid transitions.
- Keep this module free of infrastructure dependencies.

**Done when:** invalid ownership/payment transitions are rejected by unit tests.

## Phase 2: ports and in-memory adapters — implemented

- Define `EntitlementStore`, `PaymentRail`, and `CredentialStore` traits.
- Implement in-memory adapters for service tests.
- Define domain-level payment and credential types.

**Done when:** a complete purchase can be tested without PostgreSQL or a Fiber node.

Implemented in `src/ports.rs`, `src/adapters/memory.rs`, and `tests/phase2.rs`.
The three ports are object-safe async traits. `MemoryStore` implements both
storage ports using shared state so ownership transfer and credential rotation
are atomic. Reservation and payment ids reject conflicting retries. Completion
retries return the original credential issuance snapshot; current credential
validity must be read through `CredentialStore`.

The purchase test drives the ports directly. This is not the Phase 5 application
service. Its caller verifies settlement before completing transfer; the storage
port itself cannot verify an external payment or merchant authority. Payment
settlement and storage updates are not an atomic cross-system transaction.

Scope and limits:
- Payment receipt and unpaid expiry are explicit simulation helpers, absent from
  `PaymentRail`. No funds move and no Fiber RPCs are called.
- Invoice observations are separate from payer payment states; polling may skip
  intermediate observations. Held TLC expiry is not simulated or validated.
- Credentials are ownership/redemption metadata, not production bearer secrets.
- Memory state has no durability or expiry worker and is not wired into AppState.
- This slice preserves the existing single-transfer `Sold` lifecycle. Relisting,
  account registration, merchant authorization, and external transfer enforcement
  are not implemented here.
- PostgreSQL and Fiber implementations remain Phases 3 and 4 respectively.

Validation (2026-12-08): six Phase 2 tests and nine existing library tests passed
with Rust/Cargo 1.95.0; existing warnings remain in health/config code. No new
dependencies were added.

Reproduce from `server`:

```bash
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test phase2 --lib
```

Offline execution requires dependencies already cached. Tests cover simulated
purchase/redemption, competing buyers, ownership checks, conflicting retries,
credential revocation, cancellation before/after receipt, and unpaid expiry.

## Phase 3: PostgreSQL adapter

- Add migrations for entitlements, listings, trades, payments, credentials, redemptions, and outbox events.
- Implement row-locked reservation.
- Implement idempotency keys and monotonic state updates.

**Done when:** competing reservations and duplicate retries are safe.

Storage-port adapter implemented and validated (2026-12-08):
`PostgresStore` implements `EntitlementStore` and `CredentialStore`, with
entitlements, reservation trades, credentials, redemptions, and transfer outbox
records. Six live PostgreSQL tests passed, including concurrency and rollback.
See [PostgreSQL adapter notes](postgres-adapter.md) for contracts and rerun steps.

Outstanding from this phase's original schema list: listings/prices and payment
persistence. These require application contracts beyond the existing Phase 2
ports; the reservation trade schema will also need the later payment workflow.
The storage adapter is complete for the current ports, not the entire original
Phase 3 schema list.


## Phase 4: Fiber adapter

- Implement the `PaymentRail` port over Fiber JSON-RPC.
- Add invoice creation, status retrieval, settlement, and cancellation.
- Keep settlement preimages inside the payment service; never expose them through HTTP.

**Done when:** the adapter passes contract tests against a fake RPC and the verified Fiber testnet flow.

Implementation and contract tests complete (2026-12-08): `FiberPaymentRail`
implements hold-invoice creation, status lookup, settlement and cancellation.
Migration `0003_fiber_payments.sql` adds durable payment intents and monotonic
invoice observations, addressing the recipient-payment persistence portion
previously outstanding in Phase 3. Five fake-Fiber HTTP tests with real
PostgreSQL passed, including transport timeout recovery. Six storage tests and
15 library/memory tests also passed. See [Fiber adapter notes](fiber-adapter.md).

Still required for full Phase 4 validation: a real payment using this new SHA256
adapter against funded Fiber nodes. Prior research experiments are not a test
of this adapter. Service wiring, secret-file loading and reconciliation workers
remain separate application work.

## Phase 5: trade application service — implemented; live integration pending

- Reserve entitlement and snapshot price.
- Create payment intent through the outbox.
- Reconcile Fiber status.
- Settle only after the entitlement checks pass.
- Transfer ownership and rotate credentials in one database transaction.
- Recover unresolved trades after restart.

**Done when:** crash, timeout, duplicate event, cancellation, and double-purchase tests pass.

Implemented on 2026-12-10 in `src/trade.rs`,
`src/adapters/postgres_trade.rs`, and migration `0004_trade_workflow.sql`.
Listing creation, immutable price snapshots, reservation and durable payment
work now commit together. A leased polling worker reconciles payment state,
records a single settlement/cancellation decision, and completes ownership,
credential rotation and workflow/outbox updates atomically. Low-level storage
release/transfer methods reject managed workflow trades.

Validation: 12 workflow tests using real PostgreSQL and simulated payments
passed, alongside six PostgreSQL adapter tests, five fake-Fiber HTTP contract
tests, and 15 library/memory tests (38 total). Crash points, unknown responses,
cancellation races, stale workers, competing buyers and rollback are covered.
See [Trade service notes](trade-service.md) for composition and rerun steps.

This also implements the listings/price snapshot portion left open in Phase 3.
The application service and worker are now composed in main by Phase 6 Step 2.
Authenticated listing and purchase HTTP handlers are now implemented in Phase 6 Steps 3–4. Phase 4's real Fiber payment validation is still pending and
is required before claiming the full flow works with real payments.


## Phase 6: HTTP API

### Step 1: accounts and authentication — implemented (2026-12-10)

- Users migration and replaceable `AccountStore` with PostgreSQL implementation.
- Argon2id password hashing and 15-minute HS256 access tokens.
- Authenticated-user extractor that verifies token claims and enabled accounts.
- Mounted register/login/me routes, OpenAPI, input limits and auth rate category.
- Existing `JWT_ACCESS_SECRET` now requires at least 32 bytes; documented in `.env.example`.
- Six authentication tests passed; full regression suite: 44 passed.

See [Authentication API notes](authentication.md). Email verification, password
reset, refresh tokens and session revocation remain deferred. No merchant roles
or separate seller/buyer account types were added.

### Step 2: application wiring — implemented (2026-12-12)

- Real Fiber adapter, PostgreSQL trade repository and TradeService composed at startup.
- Dedicated settlement-key file and optional RPC auth-token file loaded without fallback generation.
- Persisted payment hashes and node endpoint checked before workers start.
- Trade service exposed in AppState; configurable workers start only after HTTP binds.
- Supervised worker failures and bounded HTTP/worker shutdown with recoverable leases.
- Six runtime unit tests and two composition/recovery tests added; all 52 tests passed.

See [Startup and worker notes](startup.md) for required key provisioning,
configuration and rerun instructions. Live funded-node validation remains pending.

### Steps 3–4: entitlement/listing and purchase HTTP APIs — implemented (2026-12-12)

- Public available-listing browsing/detail and bounded UUID cursor pagination.
- Owner-scoped entitlement collection/detail, with no reservation data exposure.
- Listing creation and asynchronous checkout using authenticated identities and UUID idempotency keys.
- Participant-scoped trade status, buyer-only payment instructions, and buyer-only cancellation requests.
- PostgreSQL read port/adapter and pagination indexes; immutable price snapshots remain in the existing trade service.
- OpenAPI routes and safe response DTOs; money is represented as decimal strings.
- Nine marketplace API tests added; all 61 tests passed with real PostgreSQL and simulated/fake payment adapters.

See [Marketplace API contract](marketplace-api.md) for request/response examples,
error codes, access rules, and rerun instructions. These routes do not provide
entitlement provisioning, merchant verification or redemption bearer codes.

Remaining steps:

### Step 5: controlled redemption — implemented (2026-12-12)

- Added authenticated owner-only `POST /v1/entitlements/{id}/redeem`.
- Added atomic `CredentialStore::redeem_entitlement` to memory and PostgreSQL adapters.
- Reused the existing credentials/redemptions tables; no migration was required.
- Added OpenAPI documentation and wrong-owner/single-use integration coverage.
- Full suite: 62 tests passed with real PostgreSQL and simulated/fake payments.

See [Redemption API notes](redemption-api.md). Merchant operator redemption,
external provider verification, and customer-facing bearer credentials remain
deferred until a merchant authorization/integration contract is defined.
5. Implement authorized customer-facing credential redemption.
6. Complete API integration tests and documentation, including live Fiber validation.

### Step 6: API verification and documentation — implemented (2026-12-12)

- Added the server runbook with setup, startup, smoke-test, verification and scope instructions.
- Added API references for authentication, marketplace/checkout, and redemption.
- Added OpenAPI route/schema coverage and database-backed HTTP integration tests.
- Added `.github/workflows/backend.yml` for Rust formatting and PostgreSQL-backed tests.
- Added `.github/workflows/mobile.yml` for npm install, TypeScript, Expo lint and tests.

CI verifies the documented contracts and simulated/fake payment paths. It does
not claim live Fiber compatibility, EAS signing, or a production deployment.


- Add listing, trade, payment-status, and redemption endpoints.
- Keep handlers thin: parse input, call application service, map result.
- Preserve idempotency and authorization at the service boundary.

**Done when:** the complete buyer/seller/merchant demo flow works through HTTP.

## Phase 7: operational hardening

- Harden the Phase 5 polling/reconciliation worker with operational backoff, monitoring and deployment configuration.
- Add structured audit events and redacted logs.
- Add metrics for payment latency, failures, and unresolved trades.
- Add deployment configuration and a reproducible local runbook.

## Deferred

- CKB Cell entitlement backend.
- Shared-preimage atomic exchange.
- LSP-dependent onboarding.
- Partial transfers and partial redemption.
- Split payouts and royalties.
