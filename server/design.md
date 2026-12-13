# Reworth Backend Design

**Status:** Initial design draft  
**Scope:** Coordinator-assisted MVP  
**Implementation target:** Rust and Axum  
**Current payment rail:** Fiber Network  
**Current entitlement backend:** PostgreSQL  
**Future entitlement backend:** CKB Cells

## 1. Purpose

Reworth is a marketplace for reselling transferable prepaid services, tickets, memberships, subscriptions, and usage credits.

The MVP must support one complete, understandable flow:

1. A seller lists an entitlement.
2. Reworth validates and reserves it.
3. A buyer pays through Fiber.
4. Reworth confirms settlement.
5. Reworth transfers ownership and rotates the redemption credential.
6. A participating merchant verifies and consumes the entitlement through Reworth.

The MVP is coordinator-assisted. Reworth remains authoritative for entitlement ownership, reservation, credentials, and redemption. Fiber is the payment rail.

This design does not claim trustless or atomic exchange between PostgreSQL and Fiber.

## 2. Goals

- Keep the consumer experience fiat-first and hide node/channel details.
- Support a real Fiber payment for every completed demo trade.
- Prevent two buyers from purchasing the same entitlement.
- Prevent a seller from redeeming an escrowed or transferred entitlement.
- Make payment and ownership transitions idempotent and recoverable.
- Keep payment integration replaceable.
- Keep entitlement storage replaceable so CKB Cells can be added later.
- Make the MVP small enough to build and demonstrate quickly.

## 3. Non-goals for the MVP

- Entitlements represented as CKB Cells in the normal purchase flow.
- Trustless atomic exchange between a CKB Cell and a Fiber payment.
- User-operated Fiber nodes or channels.
- Partial entitlement transfers or partial consumption.
- Multi-party royalties and split payouts.
- Offline merchant redemption.
- Arbitrary subscription semantics.
- General-purpose wallet custody.
- LSP-dependent onboarding.

## 4. Trust and custody model

Reworth is trusted to:

- validate seller-provided entitlement information;
- reserve and release entitlements;
- decide when a trade may settle;
- issue and revoke redemption credentials;
- finalize ownership in its entitlement store;
- authorize merchant redemption.

Fiber protects the payment-channel transfer and its hash-locked settlement behavior. It does not independently enforce the PostgreSQL ownership transition.

If Reworth receives the buyer payment and later pays the seller, those are two separate Fiber payments with separate failure states:

```text
buyer -> Reworth
Reworth -> seller
```

An internal database balance is not treated as a Fiber payment.

## 5. Component architecture

```text
                    +----------------------+
                    |  Buyer / Seller UI   |
                    +----------+-----------+
                               |
                               v
                    +----------------------+
                    |   Axum HTTP API      |
                    +----------+-----------+
                               |
              +----------------+----------------+
              |                                 |
              v                                 v
   +-----------------------+         +-----------------------+
   | Trade/Entitlement     |         | Credential service    |
   | domain services       |         | issue/revoke/verify   |
   +-----------+-----------+         +-----------+-----------+
               |                                 |
               v                                 v
   +-----------------------+         +-----------------------+
   | EntitlementStore      |         | CredentialStore       |
   | PostgreSQL MVP        |         | PostgreSQL MVP        |
   +-----------+-----------+         +-----------------------+
               |
               v
   +-----------------------+
   | PaymentRail           |
   | Fiber RPC adapter     |
   +-----------+-----------+
               |
               v
       +---------------+
       | Fiber node(s) |
       +---------------+

Merchant -> redemption verification/redeem API
```

The domain layer must not depend directly on Fiber RPC types or PostgreSQL query details.

## 6. Replaceable boundaries

### EntitlementStore

The MVP implementation is `PostgresEntitlementStore`.

Required operations:

```text
create_entitlement
reserve_entitlement
release_reservation
transfer_ownership
get_entitlement
verify_redeemability
record_redemption
```

The future implementation is `CkbCellEntitlementStore`. PostgreSQL may remain as an index and workflow store even after CKB becomes the ownership backend.

### PaymentRail

The MVP implementation is `FiberPaymentRail`.

Required operations:

```text
create_invoice
get_invoice
get_payment
settle_invoice
cancel_invoice
```

The adapter returns Reworth-owned domain types rather than exposing Fiber JSON structures throughout the application.

### CredentialStore

The MVP implementation is `DatabaseCredentialStore`.

It stores hashes and lifecycle metadata for redemption credentials. It does not store Fiber settlement preimages as user credentials.

Required operations:

```text
issue_credential
revoke_credential
verify_credential
consume_credential
```

## 7. Domain state machines

### Entitlement

```text
Draft -> Available -> Reserved -> Sold -> Redeemed
                       |           |
                       v           v
                    Available    Expired
```

Rules:

- Only `Available` entitlements can be reserved.
- A reservation has an expiry time.
- A seller cannot redeem while the entitlement is `Reserved` or `Sold`.
- `Sold` is reached only after confirmed payment settlement and ownership transfer.
- `Redeemed` is terminal for the MVP.

### Trade

```text
Created -> Reserved -> PaymentPending -> Paid -> Completed
              |              |             |
              v              v             v
          Cancelled      Unresolved     Failed
```

`Unresolved` means the external payment outcome is unknown. It must not be treated as failure.

### Payment

```text
InvoicePending -> InvoiceCreated -> Inflight -> Settled
                                      |          |
                                      v          v
                                  Failed     Reconciliation
```

Fiber-specific statuses such as `Received`, `Paid`, `Success`, and `InvoiceCancelled` are mapped into this domain state machine.

## 8. Purchase sequence

### Reservation

1. Buyer submits a listing and an idempotency key.
2. The API opens a database transaction.
3. It locks the entitlement row.
4. It verifies that the entitlement is `Available`, valid, and unexpired.
5. It snapshots the listing price and creates a `Trade` in `Reserved`.
6. It creates a `Payment` in `InvoicePending`.
7. It commits and returns the trade ID.

Only one transaction can successfully reserve a given entitlement.

### Invoice creation

1. A worker claims the `InvoicePending` payment.
2. It generates a cryptographically random 32-byte settlement preimage.
3. It computes the configured payment hash.
4. It calls Fiber `new_invoice` with the payment hash and amount.
5. It stores the invoice address and payment hash.
6. It changes the trade to `PaymentPending`.

The preimage is a settlement secret controlled by Reworth. It is never returned to the buyer or merchant as an access credential.

### Payment and settlement

1. Buyer receives the invoice address.
2. Buyer pays through Fiber.
3. A reconciliation worker calls `get_invoice` and `get_payment`.
4. `Received`/`Inflight` means payment is held and the entitlement remains reserved.
5. Reworth checks that the entitlement is still valid and the reservation has not expired.
6. Reworth calls `settle_invoice` with the stored preimage.
7. Reworth confirms the final Fiber outcome.
8. A database transaction marks the payment `Settled`, transfers ownership, revokes the seller credential, issues the buyer credential, and marks the trade `Completed`.

The ownership transaction must be idempotent. A retry after a crash must not create a second credential or transfer the entitlement twice.

## 9. Failure and recovery rules

| Situation | Required behavior |
|---|---|
| Invoice creation request times out | Reconcile by payment hash/trade ID before retrying. Do not create a second reservation. |
| Buyer never pays | Reservation expires only after the authoritative Fiber outcome is known. |
| Payment reaches `Received` | Keep entitlement reserved. Settle or cancel explicitly. |
| Wrong preimage supplied | Record settlement failure; do not mark the trade paid. |
| Payment is cancelled | Mark payment failed and release the reservation. |
| Payment settles and server crashes before ownership transfer | On restart, observe the persisted Fiber outcome and complete the idempotent ownership transition. |
| Settlement RPC times out | Mark the trade `Unresolved`; poll Fiber until a terminal outcome is known. |
| Duplicate payment event | Apply only monotonic state transitions; ignore an already-applied event. |
| Seller attempts redemption during reservation | Reject redemption because the seller credential is not redeemable in that state. |
| Entitlement expires during checkout | Do not settle. Move the trade to a recoverable failure state and release only after payment outcome is known. |
| Reworth loses Fiber connectivity | Keep trades unresolved and run reconciliation when connectivity returns. |

The system must never release an entitlement solely because an HTTP request timed out.

## 10. Credentials

The MVP uses random bearer credentials.

When issuing a credential:

1. Generate a random high-entropy token.
2. Return the raw token once over an authenticated transport.
3. Store only a cryptographic hash and lifecycle metadata.

Credential records contain:

```text
id
entitlement_id
owner_id
credential_hash
status: active | revoked | redeemed
issued_at
expires_at
redeemed_at
version
```

When ownership changes, the previous credential is revoked and a new credential is issued. Redemption uses an atomic database update so a one-time entitlement cannot be redeemed twice.

The settlement preimage and redemption credential are separate secrets with separate purposes.

## 11. Initial persistence model

### entitlements

```text
id
seller_id
owner_id
kind
merchant_id
description
valid_from
valid_until
status
version
created_at
updated_at
```

### listings

```text
id
entitlement_id
seller_id
price_amount
payment_asset
status
created_at
expires_at
```

### trades

```text
id
entitlement_id
listing_id
seller_id
buyer_id
price_amount
payment_asset
status
idempotency_key
reservation_expires_at
created_at
updated_at
```

### payments

```text
id
trade_id
rail
invoice_address
payment_hash
settlement_secret_ciphertext
status
failure_code
amount
fee
created_at
updated_at
```

The settlement secret must not appear in logs, ordinary API responses, or event payloads. Production storage should use a proper secret-management mechanism; the MVP may use an explicitly documented encrypted-at-rest development configuration.

### credentials

```text
id
entitlement_id
owner_id
credential_hash
status
issued_at
expires_at
redeemed_at
version
```

### redemptions

```text
id
entitlement_id
credential_id
merchant_id
status
redeemed_at
request_id
```

### outbox_events

```text
id
aggregate_type
aggregate_id
event_type
payload
attempts
available_at
processed_at
created_at
```

The outbox drives invoice creation, payment reconciliation, settlement retries, and notifications without placing external Fiber calls inside database transactions.

## 12. HTTP API draft

### Health

```text
GET /health
```

### Entitlements

```text
POST /entitlements
GET  /listings
GET  /entitlements/:id
```

### Trades

```text
POST /trades
GET  /trades/:id
POST /trades/:id/cancel
```

`POST /trades` requires an idempotency key. It returns a trade ID and a status. The invoice may be pending while the payment worker creates it.

### Payments

```text
GET /trades/:id/payment
```

The response may include the invoice address and public payment status. It must not include the settlement preimage.

### Redemption

```text
POST /redemptions/verify
POST /redemptions/redeem
```

The merchant sends a credential and merchant identity. The server validates ownership, entitlement validity, credential status, and one-time-use rules.

## 13. CKB migration path

The domain model should not assume that PostgreSQL is permanently authoritative.

The future `CkbCellEntitlementStore` would:

- associate an entitlement with a Cell outpoint;
- read current ownership from the Cell or an indexer;
- create transfer, claim, and refund transactions;
- verify transaction finality;
- coordinate Cell state with the existing trade state machine.

During migration, PostgreSQL can remain the marketplace index while CKB becomes the ownership proof for a new entitlement type. The current Fiber payment adapter can remain unchanged.

This migration does not automatically create trustless atomicity. Safe shared-preimage exchange still requires compatible CKB claim/refund scripts, deadline ordering, transaction finality rules, and recovery behavior.

## 14. Implementation sequence

### Phase 1: domain foundation

- Define entitlement, listing, trade, payment, credential, and redemption types.
- Implement explicit state-transition validation.
- Add idempotency-key handling.

### Phase 2: persistence

- Add PostgreSQL migrations.
- Implement row locking for reservations.
- Implement the outbox table and worker claim logic.

### Phase 3: Fiber adapter

- Implement the `PaymentRail` trait.
- Add `new_invoice`, `get_invoice`, `get_payment`, `settle_invoice`, and `cancel_invoice` calls.
- Add polling reconciliation.
- Record Fiber request/response identifiers without recording secrets.

### Phase 4: purchase and credentials

- Implement reservation and checkout.
- Issue and revoke credentials.
- Implement merchant verification and one-time redemption.

### Phase 5: recovery verification

- Test duplicate trade requests.
- Test cancellation before and after payment receipt.
- Test crash after Fiber settlement and before ownership transfer.
- Test unknown payment outcomes.
- Test expired entitlements.

### Phase 6: demo surface

- Add the smallest buyer, seller, and merchant flows.
- Show the real Fiber payment in the demonstration.
- Label any simulated fiat conversion, merchant, or payout behavior.

## 15. Deferred decisions

- Whether Reworth pays sellers directly through Fiber or uses an external payout provider.
- Whether a hosted LSP is required.
- Whether credentials become signed and buyer-bound.
- Whether any entitlement category should move to CKB Cells.
- Whether partial redemption is a product requirement.
- Whether settlement secrets need a managed secret service before deployment.

## 16. Environment configuration

These names are proposed configuration, not currently implemented variables. The server should fail fast when required values are missing and should never log secret values.

### Minimum MVP configuration

```text
NODE_ENV=development
PORT=3001

DATABASE_HOST=127.0.0.1
DATABASE_PORT=5432
DATABASE_USER=reworth
DATABASE_PASSWORD=password
DATABASE_NAME=reworth
DATABASE_SSL=false

REDIS_HOST=127.0.0.1
REDIS_PORT=6379
REDIS_PASSWORD=
REDIS_TLS=false
REDIS_DEFAULT_TTL=900

TRUST_PROXY_HEADERS=false
TRUSTED_PROXY_IPS=

FIBER_RPC_URL=http://127.0.0.1:8227
FIBER_CURRENCY=Fibt
FIBER_INVOICE_EXPIRY_SECONDS=600
FIBER_FINAL_EXPIRY_DELTA_MS=57600000
FIBER_PAYMENT_TIMEOUT_SECONDS=60
FIBER_POLL_INTERVAL_MS=1000

RESERVATION_TTL_SECONDS=900
```

`FIBER_FINAL_EXPIRY_DELTA_MS` is shown at 16 hours because the tested Fiber release rejects shorter final TLC expiry values. It must remain configurable until the deployed Fiber version and timeout contract are fixed.

### Secret configuration

Prefer file-backed secrets in deployment:

```text
FIBER_AUTH_TOKEN_FILE=/run/secrets/fiber_rpc_token
REWORTH_MASTER_KEY_FILE=/run/secrets/reworth_master_key
REWORTH_CREDENTIAL_PEPPER_FILE=/run/secrets/reworth_credential_pepper
```

`REWORTH_MASTER_KEY_FILE` protects settlement-secret ciphertext at rest. The settlement preimage itself is generated per trade and is never configured as an environment variable.

`REWORTH_CREDENTIAL_PEPPER_FILE` adds server-held secret material when hashing redemption credentials. Raw credentials, Fiber preimages, and private keys must not appear in logs or ordinary API responses.

The Fiber node's own key password, such as `FIBER_SECRET_KEY_PASSWORD`, belongs to the FNN process configuration. The Axum server should access the node through its restricted RPC endpoint rather than handling the node's private key directly.

### Optional operational configuration

```text
WORKER_CONCURRENCY=4
OUTBOX_POLL_INTERVAL_MS=1000
```

These values affect deployment behavior, not entitlement semantics.

### Future CKB and LSP configuration

These should not be required by the coordinator-assisted MVP:

```text
CKB_NETWORK=testnet
CKB_RPC_URL=https://testnet.ckb.dev/
CKB_INDEXER_URL=
CKB_ENTITLEMENT_CODE_HASH=
CKB_ENTITLEMENT_HASH_TYPE=type
FIBER_LSP_URL=
FIBER_LSP_API_TOKEN_FILE=
```

The CKB script and Cell layout should be configured only when a `CkbCellEntitlementStore` is enabled. An LSP URL or token must not be silently required by the direct-node MVP.
