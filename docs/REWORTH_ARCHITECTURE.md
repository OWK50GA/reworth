# Reworth System Architecture

**Status:** Draft for the hackathon MVP and the next production milestone  
**Audience:** backend, mobile, infrastructure, merchant-integration, and security contributors  
**Primary implementation:** Rust backend with an Expo/React Native client  
**Last reviewed:** 2026-12-18

This document describes how Reworth works, which boundaries are already implemented, which boundaries are deliberately provisional, and where each responsibility belongs. It is written for someone who needs to change the system safely without rediscovering its invariants from individual handlers.

The most important distinction is between the **current MVP** and the **target settlement architecture**:

* The current MVP has a real Fiber JSON-RPC payment adapter and a PostgreSQL entitlement model.
* The current MVP does not yet make entitlement ownership authoritative in a CKB Cell.
* Fiber settles a Fiber-supported digital asset. It does not directly settle NGN, USD, or another fiat currency.
* Liquidity, exchange-rate quoting, off-ramping, and merchant fiat payout are separate boundaries and are not silently treated as trustless.

## 1. System overview

Reworth is a marketplace for transferable prepaid services. A seller publishes an **Offer** that describes a transferable **Pass**. A buyer discovers an Offer through browsing or a shareable link, starts checkout with an account or a pseudonymous guest session, pays through Fiber, and receives an entitlement that can later be redeemed.

The product hides protocol details from the consumer, but the backend keeps settlement and ownership transitions explicit:

```text
                         ┌──────────────────────────┐
                         │   Mobile / web client    │
                         │  fiat-first presentation  │
                         └────────────┬─────────────┘
                                      │ HTTPS/JSON
                                      ▼
┌──────────────────────────────────────────────────────────────────────┐
│                         Reworth API                                  │
│ Axum routes · auth · guest principal · rate limits · OpenAPI          │
└──────────────┬─────────────────────┬───────────────────┬──────────────┘
               │                     │                   │
               ▼                     ▼                   ▼
       ┌──────────────┐      ┌──────────────┐     ┌──────────────┐
       │ PostgreSQL   │      │ Redis        │     │ Object store │
       │ source of    │      │ rate-limit   │     │ offer media  │
       │ truth        │      │ windows      │     │ S3-compatible│
       └──────┬───────┘      └──────────────┘     └──────────────┘
              │ durable work and ownership state
              ▼
       ┌──────────────┐       JSON-RPC       ┌─────────────────────┐
       │ Trade worker │────────────────────▶│ Fiber node           │
       │ leases/retry │◀────────────────────│ invoices/settlement  │
       └──────┬───────┘                     └──────────┬──────────┘
              │                                        │ asset route
              │ future Cell integration                ▼
              ▼                              ┌─────────────────────┐
       ┌──────────────┐                     │ Fiber hub / LP       │
       │ CKB Cell     │                     │ channels/liquidity   │
       │ entitlement  │                     └──────────┬──────────┘
       │ (planned)    │                                │
       └──────────────┘                                ▼
                                             Fiber-supported asset
```

### 1.1 Authority model

PostgreSQL is authoritative for the current MVP's users, Pass and Offer inventory, reservations, trade workflows, Fiber payment intents, credentials, redemptions, notifications, preferences, and guest sessions.

Fiber is authoritative for whether a Fiber invoice has reached a terminal payment state. Reworth never treats an HTTP acknowledgement alone as proof of settlement; it reads the invoice back and accepts only the status required by the workflow.

CKB is not yet the source of truth for entitlement ownership in this MVP. The CKB Cell design in this document is a target protocol and must be implemented and tested before the backend claims on-chain entitlement finality.

### 1.2 Vocabulary

* **Pass:** consumer-facing representation of a prepaid service, ticket, membership, subscription, or usage credit.
* **Offer:** a Pass currently made available for purchase or transfer.
* **Entitlement:** the ownership record behind a Pass; the target architecture represents it with a verifiable CKB Cell.
* **Credential:** backend authorization metadata for using an entitlement. It is not a bearer redemption secret.
* **Listing:** settlement-critical record containing seller, entitlement, price, expiry, and listing status.
* **Merchant display data:** unverified JSONB in the MVP. It describes the provider shown to consumers and does not prove merchant registration.
* **Guest buyer:** pseudonymous principal identified by a secret-backed guest session.
* **Liquidity provider (LP):** Fiber participant or service providing asset inventory, channels, routing, or conversion liquidity.

## 2. Goals and non-goals

### 2.1 Goals

1. Keep the consumer experience fiat-first and hide unnecessary blockchain mechanics.
2. Make payment, ownership, redemption, and notification transitions durable and recoverable.
3. Make retries safe when a client or worker cannot tell whether an external mutation succeeded.
4. Permit guest checkout without weakening ownership checks.
5. Keep settlement rails replaceable behind ports.
6. Make the fiat/asset boundary explicit: quote, asset amount, exchange-rate lifetime, and payout policy must be identifiable.
7. Provide a path from a database-backed entitlement to a CKB-verifiable Cell without rewriting HTTP contracts.
8. Fail closed for ambiguous ownership, payment, credential, and settlement observations.

### 2.2 Current-MVP non-goals

* Universal merchant registry or merchant verification.
* Fiat payment processor or automatic fiat off-ramp.
* Trustless fiat-to-Fiber conversion.
* Complete CKB entitlement Cell script and transaction builder.
* General multi-asset routing or liquidity management.
* Password recovery, email verification, MFA, refresh-token rotation, or account recovery.
* Push notifications; the current feature is an in-app inbox with device-side guest saves.
* General entitlement models beyond the current unit-based Pass contract.

## 3. Components and code map

The backend is composed at startup in `server/src/main.rs` and `server/src/state.rs`. Production adapters are selected there; domain services depend on ports rather than SQL or HTTP clients.

| Component | Responsibility | Main locations |
| --- | --- | --- |
| HTTP composition | listener, middleware, route aggregation, shutdown | `server/src/main.rs`, `server/src/app.rs` |
| Configuration | environment parsing, secret paths, connection settings | `server/src/config.rs` |
| Authentication | password verification, JWT issuance, account identity | `server/src/auth.rs`, `server/src/handlers/auth.rs` |
| Principal resolution | account/guest exclusivity and ownership identity | `server/src/principal.rs` |
| Marketplace service | public Offer reads, metadata/media composition, publishing | `server/src/marketplace.rs` |
| Trade service | reservation, payment workflow, worker processing, cancellation | `server/src/trade.rs` |
| Fiber rail | durable intent, preimage, RPC, readback, recovery | `server/src/adapters/fiber.rs` |
| Entitlement store | credentials, reservation, transfer, redemption | `server/src/adapters/postgres.rs` |
| Trade repository | listings, checkout, workflows, leases, notifications | `server/src/adapters/postgres_trade.rs` |
| Marketplace reader | public inventory and Pass projection | `server/src/adapters/postgres_marketplace.rs` |
| Preferences store | onboarding, preferences, saved searches | `server/src/adapters/postgres_preferences.rs` |
| Guest store | activity, pins, linking, cleanup | `server/src/adapters/postgres_guest.rs` |
| Notification store | inbox, dedupe, read state, saves | `server/src/adapters/postgres_notifications.rs` |
| Object media | validated URLs and object-key safety | `server/src/storage.rs`, `server/src/adapters/postgres_offer_media.rs` |
| Redis cache | rate-limit counters and TTL windows | `server/src/cache.rs`, `server/src/middleware/rate_limit.rs` |
| Worker runtime | leased trade polling, retry, shutdown, guest cleanup | `server/src/runtime.rs`, `server/src/main.rs` |
| Mobile API client | typed calls, idempotency, session persistence | `mobile/src/data/api.ts`, `mobile/src/state/` |

### 3.1 Port boundaries

The main interfaces are in `server/src/ports.rs`, `server/src/trade.rs`, `server/src/marketplace.rs`, `server/src/guest.rs`, `server/src/notifications.rs`, and `server/src/preferences.rs`.

The domain layer must not import Fiber RPC types, Axum extractors, SQLx rows, or Redis clients. Adapters translate external representations into port contracts.

The payment port is:

```text
create_invoice(InvoiceRequest) -> Invoice
invoice(PaymentId)             -> Invoice
settle(PaymentId)              -> Invoice
cancel(PaymentId)              -> Invoice
```

A payment observation does not grant ownership by itself. The trade repository applies it only after checking workflow phase, payment identity, amount, and reservation.

## 4. Deployment topology

### 4.1 MVP deployment

```text
Mobile app / web client
        │
        ▼
Render or similar HTTP service: Reworth API + worker
        │             │             │
        ▼             ▼             ▼
      Neon          Redis       S3-compatible media bucket
   PostgreSQL
        │
        ▼
Fiber node reachable over authenticated/private HTTP JSON-RPC
        │
        ▼
Fiber hub / liquidity provider and supported test asset
```

The API and trade worker currently run in one process. Horizontal deployment may start multiple workers; PostgreSQL leases and workflow locks are the coordination mechanism. API-only and worker-only roles can be split later without changing the domain contracts.

### 4.2 Startup ordering

1. Initialize structured tracing.
2. Parse and validate configuration.
3. Load the private Fiber settlement key and optional RPC bearer token.
4. Build the PostgreSQL pool.
5. Run migrations.
6. Build and ping Redis.
7. Construct Fiber and verify persisted key/node bindings.
8. Compose state and routes.
9. Bind the HTTP listener.
10. Emit the startup log.
11. Start trade workers and guest cleanup.
12. Serve HTTP with graceful shutdown.

The server does not start workers if database, Redis, secret-file, or Fiber-binding checks fail. The settlement key is never generated as a fallback because changing it makes outstanding payment intents unrecoverable.

### 4.3 Configuration classes

| Class | Examples | Handling |
| --- | --- | --- |
| Required infrastructure | database, Redis, JWT secret | startup failure when missing or invalid |
| Fiber settlement | RPC URL, currency, expiry, settlement key | startup validation and binding check |
| Product policy | reservation TTL, concurrency, guest limits | typed bounds before workers start |
| Optional integrations | media URL, RPC auth, CA file | feature-disabled or defaulted |

Secret files must be private, nonempty, UTF-8, and bounded in size. Secret contents never appear in logs or API responses.

## 5. Actors and trust boundaries

### 5.1 Actors

* **Visitor:** browses public Offers and opens shareable links.
* **Guest buyer:** creates a pseudonymous session, checks out, polls, cancels while allowed, receives payment notifications, and redeems a completed Pass.
* **Account buyer:** has the same purchase capabilities plus onboarding, preferences, saved searches, focused notifications, and persistent history.
* **Seller:** authenticated account that owns an entitlement and publishes an Offer.
* **Merchant display identity:** provider named in Offer metadata; unverified until a future registry verifies it.
* **Reworth API:** coordinates reservation, Fiber settlement, entitlement transfer, and notifications.
* **Fiber node:** external invoice and settlement authority.
* **Liquidity provider:** supplies Fiber asset inventory, channels, route capacity, or conversion.
* **CKB network:** future authority for Cell ownership and script-enforced transitions.

### 5.2 Trust boundaries

1. The client is untrusted. IDs, ownership, price authority, and credential ownership are never accepted from request bodies.
2. A guest secret is a capability for one guest session, not an account identity. Only its hash is stored.
3. Merchant display data is unverified in the MVP; `verified` is server-controlled.
4. An invoice request is not proof of payment. The server must observe invoice state.
5. A settled Fiber payment proves payment of the configured Fiber asset, not fiat conversion or merchant payout.
6. Object URLs are derived only from validated object keys and configured public bases.
7. CKB Cells will be an external cryptographic boundary; database rows will become projections and recovery indexes.

## 6. Domain model

### 6.1 Pass, entitlement, credential, and Offer

```text
Entitlement
  id, owner_id
  status: available | reserved | sold | redeemed | expired
  unit, remaining_units, reservation_id?

Credential
  id, entitlement_id, owner_id, active

Listing / Offer
  id, entitlement_id, seller_id
  amount_shannons, expires_at
  status: active | reserved | sold

OfferMetadataVersion
  listing_id + version
  title, description, merchant JSONB
  city, currency, categories
  redemption instructions, restrictions, redemption window

OfferMedia
  listing_id + metadata_version
  object_key, media type, alt text, position
```

Listing data is settlement-critical. Metadata is versioned separately, so a descriptive correction does not silently change payment identity.

The MVP decrements `remaining_units` on successful transfer according to the current product contract. Redemption authorizes by active credential and owner; the credential ID is not a bearer code. If Passes later represent whole packages rather than one consumable unit per transfer, this semantic must be revised explicitly.

### 6.2 Trade and payment intent

`trades` records business reservation and ownership transfer. `trade_workflows` records asynchronous payment progress. `fiber_payments` records the external intent before the first RPC side effect.

This separation handles a trade existing before an invoice, a timeout after node-side creation, a restart before response storage, an unknown observation, and the requirement that ownership transfer waits for a terminal settlement decision.

### 6.3 Guest session

A guest session stores a hash of a high-entropy secret. The raw secret is returned once and belongs in protected device storage. The session tracks expiry, revocation, last meaningful activity, activity/consistency scores, active transaction count, linked account, and deduplicated activity events.

An active transaction pins the session. Cleanup cannot revoke or delete a pinned session, and unpinning occurs only after a terminal trade outcome. Account linking migrates eligible notifications and serializes with recipient selection.

### 6.4 Preferences and notifications

Account onboarding and preferences are durable, optional, skippable, and editable. Saved searches are account-owned and form the durable basis for availability preferences and focused alerts. Guests retain notification state on-device and receive payment-related notifications, but account-focused personalization begins only after linking.

## 7. State machines

### 7.1 Entitlement state

```text
available ──reserve──▶ reserved ──complete transfer──▶ sold ──redeem──▶ redeemed
    │                     │
    └──────expire─────────┴────expire──────────────────────────────▶ expired
                              │
                              └────release/cancel──▶ available
```

Reservation stores exact trade, seller, buyer, and entitlement identity. Release and completion require the matching reservation. A late worker cannot mutate another trade because the lease token and reservation are checked.

### 7.2 Payment state

```text
InvoicePending ──new_invoice──▶ InvoiceCreated
InvoiceCreated ──payer activity──▶ Inflight
Inflight ──node settled──▶ Settled
InvoiceCreated/Inflight ──cancel──▶ Cancelled
Inflight ──failure/expiry──▶ Failed or Unknown
Unknown ──readback──▶ Settled | Cancelled | Failed | Unknown
```

The application does not infer `Settled` from a successful mutation response. It reads back after every mutation and treats uncertainty as recoverable work.

### 7.3 Trade workflow

```text
creating ──invoice created──▶ waiting
waiting ──received / settlement decision──▶ settling
settling ──settled──▶ completing ──DB transfer──▶ completed
waiting ──cancel requested──▶ cancelling ──cancelled──▶ cancelled
nonterminal + unknown RPC ──▶ same phase + unresolved + retry time
```

A `Received` observation durably chooses the next action before another settlement RPC. A worker crash cannot cause one worker to settle while another independently cancels without consulting stored state.

### 7.4 Guest session lifecycle

```text
created ──activity──▶ active
active + checkout ──pin──▶ pinned
pinned ──terminal outcome──▶ active/retained
active ──expiry/revoke──▶ unavailable
active ──link account──▶ linked
linked ──▶ account-owned notifications
```

The session never expires during an active transaction. After final unpin, expiry is recalculated from activity and consistency policy, with bounded payment-notification retention.

## 8. Request flows

### 8.1 Public discovery

1. Client requests `GET /v1/listings` or `GET /v1/listings/{id}`.
2. PostgreSQL filters expired, unavailable, reserved, sold, and redeemed inventory.
3. Marketplace reader joins listing to the entitlement Pass projection.
4. Metadata store loads the latest version.
5. Media store loads only requested `(listing_id, metadata_version)` pairs and resolves safe URLs.
6. API returns asset amount as a decimal string, metadata, media, Pass state, status, expiry, and share route.

Metadata is optional for compatibility. The top-level `pass` projection is separate from nullable metadata so clients can render inventory state when descriptions are absent.

### 8.2 Merchant publishing

`POST /v1/merchant/offers` is the demo seller path.

1. `AuthenticatedUser` supplies the seller ID.
2. A nonzero `Idempotency-Key` UUID is required.
3. Title, categories, unit, remaining count, amount, merchant display data, and timestamps are validated.
4. A future expiry is required for a new Offer.
5. Existing matching listings are resolved before applying the new-offer expiry rule, so an exact retry can recover after a timeout.
6. PostgreSQL creates entitlement, seller credential, listing, and metadata version atomically.
7. The response is the normal listing response with `Location` and share URL.

This endpoint does not register or verify a merchant. It stores merchant display data with `verified=false`. Media upload remains separate so object existence can be checked before inserting a media row.

### 8.3 Guest session and checkout

1. Client calls `POST /v1/guest/session` and receives a raw secret once.
2. Client stores the secret in protected device storage.
3. Client sends `X-Guest-Session` on checkout, polling, cancellation, redemption, and payment-notification requests.
4. Principal extraction rejects duplicate or mixed credentials.
5. Checkout uses `Idempotency-Key` as trade identity.
6. PostgreSQL locks listing and entitlement, checks availability and seller ownership, validates guest session, enforces active-trade limit, creates reservation/workflow, pins session, and writes first notification/outbox event in one transaction.
7. API returns workflow state; client follows `Location` and reuses the same idempotency key for retries.

Guest sessions are not weaker ownership queries. Every guest trade query verifies that the principal kind matches the stored buyer identity.

### 8.4 Account checkout

Account checkout uses the same reservation and workflow path, with authenticated account ID as buyer. Accounts do not require guest pinning and receive account-addressed notifications.

### 8.5 Fiber payment workflow

The worker claims due `trade_workflows` rows using a lease token and never holds a SQL transaction across an external RPC.

#### Invoice creation

1. Claim a `creating` job.
2. Insert durable `fiber_payments` intent before external side effect.
3. Derive payment hash as `SHA256(HMAC-SHA256(settlement_key, domain_separator || payment_id))`.
4. Acquire transaction-level advisory lock for payment ID.
5. Read node state before creation to recover an invoice whose response was lost.
6. If absent, call Fiber `new_invoice` with amount, configured currency, payment hash, SHA-256 algorithm, payment expiry, final TLC expiry delta, and MPP policy.
7. Read invoice after mutation, including timeout or rejection.
8. Move workflow to `waiting` only after durable invoice observation.

#### Payment observation

1. Call Fiber `get_invoice` for a waiting workflow.
2. Verify payment ID, trade ID, amount, currency, and hash against durable intent.
3. On received payment, store settlement decision before settlement RPC.
4. Keep open invoices waiting until payment expiry or cancellation decision.
5. Treat missing node state for a known local intent as unresolved, not unpaid.

#### Settlement

1. Call `settle_invoice` with derived preimage.
2. Always read invoice back.
3. Enter `completing` only after settled readback.
4. Reject cancellation after settlement.
5. Leave timeout as retryable work without releasing entitlement or creating another payment.

#### Completion

One repository transaction locks workflow and entitlement, checks lease and reservation, revokes seller credential, issues buyer credential, transfers owner, updates listing/trade, writes outbox, emits notification, and unpins guest session. It commits all of those database changes or none.

### 8.6 Cancellation and expiry

Cancellation records buyer intent; it is not immediate proof of refund.

* Before payment is received, cancellation may cancel the invoice and release reservation after terminal observation.
* After settlement, cancellation is rejected and completion proceeds.
* Ambiguous invoice state remains unresolved and retryable.
* Reservation TTL alone does not prove an invoice is unpaid.

Clients display `unresolved=true` as “checking payment status,” not failure.

### 8.7 Redemption

Redemption requires current owner and active credential. The store locks entitlement and credential, verifies ownership/state, revokes credential, records redemption, and transitions entitlement atomically.

### 8.8 Account linking and notifications

1. Lock guest session row.
2. Remove non-payment guest notifications according to policy.
3. Remove duplicate keys already in account feed.
4. Move remaining eligible notifications to account recipient.
5. Set `linked_user_id`.

Trade notification creation locks the same guest row before recipient resolution. If notification wins, linking moves it; if linking wins, later notification insertion targets the account.

## 9. Fiber, liquidity, and fiat boundary

### 9.1 Fiber is not fiat

The API may show NGN or another fiat price, but Fiber invoice amounts are integer units of a configured Fiber asset. A fiat price must never be silently interpreted as a Fiber amount.

A target checkout quote contains:

```text
quote_id
listing_id
fiat_currency
fiat_amount
settlement_asset_id or Fiber currency
settlement_amount
exchange_rate
quoted_at
expires_at
fee_breakdown
conversion_policy
```

The quote separates product pricing from settlement. The payment intent stores exact asset amount and identity. The buyer cannot replace expected amount by editing displayed fiat value.

### 9.2 Liquidity provider responsibilities

A Fiber LP or hub may provide a funded node, channels, inbound liquidity, outbound liquidity, asset inventory, and optional conversion/payout. Creating an invoice does not create liquidity. Live validation must record node, asset, channel, counterparty, direction, and capacity.

### 9.3 Payout models

1. **Asset delivery:** merchant receives Fiber asset; Reworth promises no fiat payout.
2. **Treasury conversion:** Reworth/partner converts asset and pays merchant fiat; this introduces custody, rate, settlement, and regulatory obligations.
3. **Merchant-side conversion:** merchant/payment provider receives asset and converts independently.

The hackathon MVP should use one configured testnet asset and one known hub/LP. Developer documentation should identify the asset and testnet nature even if consumer screens remain fiat-first.

### 9.4 Atomicity boundary

The current workflow can atomically commit reservation, durable payment intent, payment observation decision, credential transfer, notification, and outbox writes.

It cannot make Fiber RPC, fiat conversion, bank payout, and a future CKB transaction one PostgreSQL transaction. Durable intents, readback, leases, idempotency, and unresolved states are the recovery model.

## 10. CKB entitlement roadmap

The target CKB model represents entitlement ownership with a Cell whose lock/data commits to entitlement identifier, metadata hash, owner lock script, remaining units, payment/preimage hash, timeout/refund path, and permitted recipient.

### 10.1 Target exchange sequence

1. Seller or Reworth constructs entitlement Cell.
2. Cell lock commits to buyer and secret hash.
3. Backend stores CKB transaction hash and Cell reference.
4. Reworth creates Fiber hold invoice with same hash.
5. Buyer verifies Cell transaction, lock conditions, amount, owner conditions, and confirmation policy.
6. Buyer pays Fiber invoice.
7. Reworth settles with preimage.
8. Preimage becomes available through the agreed Fiber observation path.
9. Buyer or relayer submits CKB claim using preimage.
10. Indexer observes resulting Cell and backend marks projection complete.

### 10.2 Required CKB components

* reviewed lock script or documented reusable script;
* transaction builder and witness encoder;
* CKB RPC and indexer clients;
* capacity and fee policy;
* confirmation-depth policy;
* timeout/refund transaction;
* reorg and abandoned-claim watcher;
* entitlement-to-outpoint mapping;
* controlled testnet integration tests.

The preimage must not be revealed to an unintended claimant. Reusing a hash across protocols is not sufficient to make the exchange atomic.

## 11. Persistence and migration design

Migrations are append-only. Once applied to a shared database, schema corrections use a new forward migration rather than editing an old file.

| Migration | Concern |
| --- | --- |
| `0001` | migration bootstrap |
| `0002` | entitlements, credentials, trades, redemptions, outbox |
| `0003` | Fiber payment intents |
| `0004` | listings and trade workflows |
| `0005` | users and account identity |
| `0006` | marketplace reads |
| `0007` | onboarding and preferences |
| `0008` | saved searches |
| `0009` | versioned Offer metadata and redemption dates |
| `0010` | notifications |
| `0011` | guest sessions |
| `0012` | guest activity scoring |
| `0013` | guest notification identity and dedupe |
| `0014` | guest notification saves |
| `0015` | guest activity-event deduplication |
| `0016` | finite guest-session transaction pins |
| `0017` | unit-based Pass contract |
| `0018` | Offer media |

### 11.1 Invariants

* One active credential per entitlement.
* One reserved trade per entitlement.
* Reserved entitlement references its reservation trade.
* Completed trade has a credential ID.
* Workflow has at most one payment intent.
* Workflow lease has both token and expiry, or neither.
* Non-null notification dedupe keys are unique.
* Saved-search mutations are constrained by authenticated user and search ID.
* Guest session pins cannot become negative.
* Active guest transaction prevents revocation and cleanup.

### 11.2 Transaction boundaries

Transactions cover checkout reservation and guest pin; payment observation and durable next action; entitlement transfer, credential replacement, trade completion, and outbox event; guest linking and notification migration; and notification creation with guest recipient resolution.

External RPC calls are outside SQL transactions. Advisory locks and durable rows protect idempotency instead.

## 12. Concurrency and idempotency

### 12.1 Client idempotency

The client supplies a stable nonzero UUID in `Idempotency-Key` for listing publication and checkout. Timeout retries use the same key and body. A different key creates a new operation; protected-field changes with the same key conflict.

### 12.2 Worker leases

The worker claims due workflow rows with lease token and expiry. Every state-changing worker operation checks that token. A stale worker cannot commit after another worker reclaims the job.

The lease must cover external operation budget; configuration rejects a lease shorter than Fiber timeout budget plus database margin.

### 12.3 Readback after mutation

For every external mutation whose response can be lost:

1. persist intent;
2. perform mutation;
3. read back by stable identity;
4. accept desired terminal state if observed;
5. otherwise preserve unresolved retry state.

This applies to Fiber invoice creation, settlement, and cancellation.

### 12.4 Lock ordering

```text
checkout:         listing/entitlement → guest session → workflow
worker finish:    entitlement → workflow → guest session → notifications
account linking:  guest session → notifications → account link
notification sync: sorted notification IDs
Fiber creation:   payment advisory lock → payment intent row
```

Any new multi-lock path must document its order and must not hold a SQL transaction across external network operations.

## 13. Authentication and authorization

### 13.1 Account authentication

The current account flow issues short-lived JWT access tokens. Password hashes are stored and never returned. Seller and buyer identities come from authenticated context.

Refresh tokens, password recovery, email verification, MFA, and token revocation are not yet implemented and are required before production-complete account recovery.

### 13.2 Guest authentication

Guest secrets are high-entropy, hashed at rest, returned once, and sent in `X-Guest-Session`. The principal extractor rejects multiple Authorization headers, multiple guest headers, mixed credentials, malformed secrets, expired sessions, revoked sessions, and unavailable guest storage.

Guest checkout is allowed, but guest sessions do not receive account-scoped saved searches, focused alerts, or account preferences.

### 13.3 Rate limiting

Redis counters cover registration/login, guest session creation, guest checkout/poll/cancel, notification endpoints, and sensitive account routes. IP identity uses trusted proxy rules only for configured proxies. Credential identity hashes normalized guest secret or extracted Bearer token and never places raw credentials in Redis keys. Health endpoints bypass Redis.

## 14. Failure handling

### 14.1 Database failure

The API returns generic unavailable responses without SQL details. Worker errors preserve retryable work. Transaction errors roll back reservation, transfer, and notification changes.

### 14.2 Redis failure

Rate-limit operations fail closed rather than silently disabling abuse controls. Health endpoints remain reachable so operators can distinguish API liveness from Redis readiness.

### 14.3 Fiber timeout

A timeout is unknown. The adapter performs readback where possible; the worker retains the workflow and retries with the same payment ID. It never creates a second payment intent for the same trade.

### 14.4 Fiber rejection

Definitive node rejection is separated from unknown transport failure. Missing node state for a known local intent is not proof of nonpayment.

### 14.5 Worker crash

Lease expiry lets a later worker reclaim the job. It resumes from durable phase and payment intent. The derived preimage remains stable across restarts while the settlement key remains stable.

### 14.6 Shutdown

Shutdown stops new claims, signals workers, drains active work to a bounded deadline, aborts and joins stuck workers, stops guest cleanup, and closes the database pool. Incomplete work remains reclaimable through its lease.

### 14.7 Object-storage failure

Upload happens before inserting `offer_media`. A failed upload must not create a row pointing to an absent object. Optional invalid media should not take down an entire listing feed once enrichment is hardened.

## 15. API surface

The generated API is served at `/openapi.json` and `/api-docs`.

| Area | Routes |
| --- | --- |
| Health | `GET /health`, `GET /health/ready` |
| Auth | `POST /v1/auth/register`, `POST /v1/auth/login`, `GET /v1/me` |
| Guest | `POST /v1/guest/session`, revoke/link routes |
| Marketplace | `GET /v1/listings`, `GET /v1/listings/{id}`, `POST /v1/merchant/offers` |
| Buyer inventory | `GET /v1/me/entitlements`, `GET /v1/entitlements/{id}` |
| Checkout | `POST /v1/trades`, `GET /v1/trades/{id}`, `POST /v1/trades/{id}/cancel` |
| Redemption | `POST /v1/entitlements/{id}/redeem` |
| Preferences | onboarding, preferences, saved-search routes under `/v1/me` |
| Notifications | inbox, read, save/sync routes under `/v1/me/notifications` |

All monetary asset amounts crossing the API are decimal strings. UUIDs are strings. Timestamps are RFC3339. Mobile must preserve `Location`, idempotency, `503`, and `unresolved` semantics.

## 16. Observability

### 16.1 Logs

Structured logs include request IDs, route category, workflow phase, and bounded error categories. Logs must not include passwords, JWTs, guest secrets, Fiber preimages, settlement keys, full payment requests, or object-storage credentials.

Startup records bound address and configured Fiber RPC URL, never settlement key or bearer token.

### 16.2 Metrics to add

* checkout rate and latency;
* invoice creation/readback/settlement/cancellation by result;
* unresolved workflow count and age;
* worker claims, lease expiry, retries, completions;
* reservation and cancellation age;
* Fiber RPC latency by method/status;
* guest creation, pin, link, cleanup;
* notification creation and account migration;
* quote expiry and conversion failures;
* CKB Cell depth and reorg events after CKB integration.

### 16.3 Alerts

Alert on growing unresolved workflows, failed Fiber readbacks, Fiber node or LP route failures, repeated settlement conflicts, worker lease expiry, guest cleanup failures, database/migration failures, and quote-to-payment discrepancies.

## 17. Testing strategy

### 17.1 Unit tests

Unit tests cover domain transitions, matching, redemption-date scoring, guest activity and bounded expiry, rate-limit identity/proxy trust, storage key validation, worker leases/shutdown, and Fiber response parsing/preimage derivation.

### 17.2 Adapter tests

Fiber tests use a controllable fake JSON-RPC HTTP server for successful hold creation, lost responses resolved by readback, retry conflicts, cancellation/expiry, rejection versus unknown transport failure, restart reuse, and changed key/node refusal. They verify adapter behavior, not public-network liquidity or real routing.

### 17.3 PostgreSQL tests

Tests require `TEST_DATABASE_URL`, apply the complete migration chain to an isolated database, and cover account ownership, concurrent reservation, workflow transitions, guest checkout/linking, notification migration/dedupe, preferences/search ownership, metadata/media, and single-use redemption.

### 17.4 Live validation

Live Fiber evidence must record node version/identity, asset identifier, payer and receiver nodes, channel and LP/hub identities, inbound/outbound capacity, invoice/payment/settlement/cancellation timestamps, node statuses, and whether conversion occurred outside Fiber.

Passing fake-RPC tests must never be reported as proof of live settlement.

## 18. Security model

### 18.1 Settlement key

The settlement derivation key is a 32-byte private secret used to derive preimages. It is not a Fiber wallet key and must not be reused as a JWT secret. Losing or changing it makes outstanding intents unrecoverable.

### 18.2 Preimages

Preimages are generated inside the Fiber adapter and sent only to settlement RPC. They are not returned through the normal trade API, logged, or stored plaintext. The future CKB claim path must define exactly which party receives the preimage and under which lock conditions.

### 18.3 Fiat conversion

Quotes can expire, move against treasury, or be paid in the wrong asset. Quote ID, asset, amount, rate, expiry, and payout status must be stored and reconciled. A completed Fiber payment does not automatically create a fiat liability unless Reworth explicitly accepts it.

### 18.4 Merchant claims

MVP merchant JSON is display data. It must not be shown as verified or authorize payout without a future merchant registry and verification flow.

### 18.5 CKB review

Before enabling Cell ownership, independently review lock script, transaction builder, timeout path, witnesses, and reorg handling. A shared SHA-256 hash alone does not make a cross-protocol exchange atomic.

## 19. Roadmap and exit criteria

### Phase 0: MVP stabilization

**Implemented:** account/guest API, Offer discovery, merchant demo publishing, PostgreSQL ownership, Fiber adapter, worker recovery, notifications, preferences, saved searches, object media, CI, and mobile API integration.

**Exit criteria:** clean database migration, non-database tests pass, typed mobile client consumes contracts, seeded media rows point to uploaded objects, and deployment secrets are private and reproducible.

### Phase 1: live Fiber and liquidity validation

Deploy or obtain a reachable Fiber node, connect to a known hub/LP, obtain the selected testnet asset, verify channels and inbound liquidity, execute real invoice/payment/settlement/cancellation/expiry tests, and record latency/status evidence.

**Exit criterion:** a real testnet payment completes end-to-end and a second run recovers correctly after a forced RPC timeout.

### Phase 2: quote and fiat boundary

Build quote and quote-expiry records, fiat/asset identifiers, exchange-rate source or treasury policy, slippage/fee presentation, quote-to-payment reconciliation, and either an off-ramp adapter or explicit asset-only merchant payout.

**Exit criterion:** every completed payment has auditable fiat amount, asset amount, rate, fee, and payout status.

### Phase 3: CKB entitlement Cell

Build Cell schema and lock script, transaction builder, CKB RPC/indexer adapter, outpoint tables, preimage claim and timeout/refund transactions, confirmation/reorg watcher, and shadow validation against PostgreSQL.

**Exit criterion:** buyer claims a testnet Cell, seller recovers after timeout, and backend projection agrees with chain across restart and reorg tests.

### Phase 4: merchant and payout operations

Build organizations/members, merchant verification, API credentials/webhooks, inventory import, payout ledger, reconciliation, disputes, refunds, and support workflows.

**Exit criterion:** pilot merchant publishes inventory, receives settlement statements, and reconciles every Offer and payout.

### Phase 5: production hardening

Add account recovery, stronger abuse controls, metrics/traces/alerts, backup/restore drills, concurrency testing, security review, incident response, and regulatory review for asset conversion and prepaid resale.

## 20. Design decisions

### 20.1 Direct Fiber JSON-RPC

Fiber exposes JSON-RPC and the adapter needs a narrow pinned method set. Direct HTTP keeps transport visible, avoids an unofficial SDK version dependency, and makes fake-RPC testing straightforward.

### 20.2 PostgreSQL coordination

Redis is suitable for bounded counters and short TTL windows. Reservations, payment intents, leases, ownership, and recovery decisions must survive Redis eviction and restart, so PostgreSQL remains source of truth.

### 20.3 Intent before external mutation

Persisting before calling Fiber makes lost responses recoverable. Calling first could make a crash indistinguishable from an absent request and create duplicate invoices.

### 20.4 Guest checkout without personalization

Guest checkout lowers first-use friction and supports pseudonymous use. Saved searches and focused alerts require durable account preferences, so they remain account benefits.

### 20.5 Versioned metadata

Offer description and redemption guidance change independently from settlement identity. Versioning preserves the descriptive contract without changing payment identity.

### 20.6 No hidden fiat claim

Showing fiat while settling a digital asset is valid only when quote and conversion boundaries are explicit. Reworth must not describe a Fiber payment as a fiat payment unless a conversion partner accepted and settled that fiat obligation.

## 21. Open questions

1. Which Fiber asset is supported for the first live pilot?
2. Who supplies inbound/outbound liquidity and bears channel/inventory risk?
3. Does Reworth pay merchants in Fiber assets or fiat?
4. Who owns exchange-rate and conversion liability?
5. What happens when a quote expires after the old amount is paid?
6. Which CKB lock script and Cell schema will be reviewed and reused?
7. Who pays CKB capacity and transaction fees?
8. What confirmation depth makes Cell transfer final?
9. How are service-provider disputes handled after transfer but before redemption?
10. Which jurisdictions and prepaid-service rules apply to resale and fiat payout?

## 22. Where to look next

* `integration.md` — frontend integration and user-facing API contracts
* `server/marketplace-api.md` — server API guide
* `server/fiber-adapter.md` — Fiber investigation and adapter report
* `server/src/trade.rs` — payment-independent workflow contract
* `server/src/adapters/fiber.rs` — Fiber RPC and recovery
* `server/src/adapters/postgres_trade.rs` — durable workflow transitions
* `server/src/ports.rs` — infrastructure-independent contracts
* `server/src/db/migrations/` — schema history
* `mobile/src/data/api.ts` — typed mobile API calls
* `server/tests/fiber_adapter.rs` — fake-RPC recovery tests
* `server/tests/marketplace_http.rs` — HTTP and OpenAPI tests

When changing a state transition, update the domain contract, PostgreSQL adapter, memory adapter, relevant tests, and this document together. When changing a payment mutation, preserve intent-before-RPC and readback-after-mutation. When adding fiat conversion or CKB operations, document the new trust boundary rather than hiding it behind the existing Fiber interface.
