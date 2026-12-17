# Phase 6, Steps 3–4: marketplace and checkout HTTP API

These routes are mounted by `build_app` and use the authenticated account and
existing trade service/worker. PostgreSQL read queries implement the separate
`MarketplaceRead` port; handlers do not issue SQL or call Fiber directly.

| Method | Endpoint | Access |
| --- | --- | --- |
| GET | `/v1/me/entitlements` | Authenticated owner |
| GET | `/v1/entitlements/{id}` | Current owner; otherwise 404 |
| GET | `/v1/listings` | Public, available listings only |
| GET | `/v1/listings/{id}` | Public, available listing only |
| GET | `/v1/listings/{id}/metadata` | Public, latest or requested metadata version |
| POST | `/v1/listings` | Authenticated owner |
| POST | `/v1/merchant/offers` | Authenticated seller; creates a unit-based Pass and Offer |
| POST | `/v1/trades` | Authenticated buyer |
| GET | `/v1/trades/{id}` | Buyer or seller |
| POST | `/v1/trades/{id}/cancel` | Buyer only |
| POST | `/v1/entitlements/{id}/redeem` | Current owner only |

Bearer authentication is the same as `/v1/me`. The server obtains buyer/seller
IDs from the token and current account, not the request body. Unknown JSON
fields are rejected, including attempts to supply buyer/seller identities.

## Pagination and visibility

Both collection GETs accept `limit` (1–100, default 20) and optional `after`
(UUID cursor). Responses contain `items` and nullable `next_cursor`. Pass the
cursor unchanged as `after` for the next page. Ordering is ascending UUID,
not chronological. Pages reflect live availability, not a snapshot across
requests, so concurrent listing changes can change later page membership.

Public listings require all of: active listing, future expiry, available
entitlement, and current owner matching the listing seller. Reserved, sold,
expired or redeemed inventory is excluded. A listing becoming unavailable
returns 404 from its public detail endpoint; follow the trade endpoint for
checkout progress. Entitlement reads do not expose reservation/buyer records.

Responses use `Cache-Control: no-store` to avoid caching ownership, invoice
instructions or stale availability. Existing application middleware still
provides request IDs, CORS and rate limiting.

## Create a listing

```http
POST /v1/listings
Authorization: Bearer <seller access token>
Idempotency-Key: <fresh nonzero UUID>
Content-Type: application/json
```

```json
{
  "entitlement_id": "<owned entitlement UUID>",
  "amount_shannons": "1000000",
  "expires_at": "2026-12-18T12:00:00Z"
}
```

Returns 201 with `Location: /v1/listings/{id}` and the listing's ID,
entitlement ID, seller ID, price, `asset: "CKB"`, and expiry. The header UUID
becomes the listing ID. Reuse it on retries. An exact semantic replay returns
the same listing even after ownership transfers; changed parameters conflict.
That replay is an acknowledgement of the original creation, not an assertion
that the listing is still available. Public detail/browse checks availability.

Expiry must be a future RFC3339 timestamp with a timezone. The database
normalizes timestamp precision to microseconds. Monetary values are positive
decimal strings in native CKB shannons, up to u64::MAX; there are no JSON floating
point monetary values or fiat conversion in this API slice. Expired/used
entitlements cannot be listed. The existing one-listing/one-transfer lifecycle
is retained; repricing and relisting are not introduced here.

## Start and follow checkout

```http
POST /v1/trades
Authorization: Bearer <buyer access token>
Idempotency-Key: <fresh nonzero UUID>
Content-Type: application/json
```

```json
{
  "listing_id": "<listing UUID>",
  "expected_amount_shannons": "1000000"
}
```

Returns 202 Accepted and `Location: /v1/trades/{id}`. The UUID becomes the trade
ID and remains the retry key. Price mismatch, self-purchase, an unavailable
listing or conflicting retries fail without creating another reservation.
Competing checkouts have one reservation winner. Persist the key client-side
before submitting; if the request times out, retry with the same key/body.

Poll `GET /v1/trades/{id}`. Its response includes the participants, entitlement
and listing IDs, snapshotted amount, reservation deadline, workflow `status`,
`unresolved`, `cancellation_requested`, and nullable payment/credential fields.
Workflow statuses are:

```text
creating_invoice → awaiting_payment → settling → completing → completed
                                 ↘ cancelling → cancelled
```

`payment_request` is returned only to the buyer while awaiting payment and
only if neither cancellation nor an unresolved outcome is recorded. Seller
views omit payment instructions. `credential_id` is buyer-only metadata and
is not a bearer redemption token. Settlement preimages, hashes, node URLs,
database errors, and adapter secrets are not in the response DTOs.

The status is the persisted coordinator phase, not a direct real-time query to
Fiber. `unresolved: true` means the worker needs reconciliation; it does not mean
the payment failed. The entitlement remains reserved. A retry of checkout after
completion/cancellation returns 200 with the terminal state; pending retries
return 202. No handler allows a caller to mark a trade paid or settle it directly.

## Cancellation

POST to `/v1/trades/{id}/cancel` with the buyer token and no body. This operation
is idempotent by trade ID; it needs no additional idempotency header. It returns
202 with `cancellation_requested: true`, not a claim that funds were released.
The worker confirms cancellation/expiry before making the entitlement available.
An already-cancelled retry returns 200. Once settlement has been chosen, the
request returns 409; this endpoint is not a post-payment refund mechanism.

## Errors and scope

Errors are JSON `{ "message": "...", "status": "<HTTP code>" }`:
400 malformed JSON/UUID/cursor/header, 401 authentication, 403 forbidden actor,
404 missing/private/unavailable resource, 409 state/idempotency conflict,
413 body over 8 KiB, 422 invalid amount/timestamp syntax, 503 unavailable storage
or uncertain operation outcome. A past listing expiry is a state conflict (409).
The existing rate limiter can also return 429.

Listing responses include `status`, `listed_at`, and the latest versioned Offer
metadata when available.
The metadata endpoint can return a specific positive version with
`?version=2`; omitting the query returns the latest version. Metadata is
descriptive catalog data and does not alter settlement identity or ownership.
The response also includes the MVP unit-based Pass descriptor with
`type: "unit_based"`, its unit, and remaining count. A successful sale decrements that count atomically with the
ownership transfer. `expires_at` remains the listing purchase expiry; the
backend does not currently verify an underlying Pass expiry.
Entitlements must be
provisioned through a controlled process for the authenticated seller's user ID;
there is deliberately no public endpoint to invent ownership. Existing arbitrary
fixture owner UUIDs are not automatically claimed by registering an email.
Customer-facing credential issuance/redemption, fiat funding, seller payouts,
and live funded-node Fiber validation remain separate work.

## Tests and reproduction

Validated on 2026-12-12: all 61 tests passed, including nine new marketplace
API checks. Rust/Cargo 1.95.0 and PostgreSQL 16.15. Existing health/config
warnings remain. Testing used a disposable database; the application database
and private environment were not changed.

`tests/marketplace_http.rs` mounts the same routers used by the app with real
PostgreSQL accounts/JWT validation and explicitly simulated payments. Tests
drive `TradeService::tick` to advance checkout deterministically. They cover
ownership changes through the complete HTTP flow, private reads, price/identity
spoofing, idempotency, competing buyers, listing visibility/pagination, uncertain
payments, asynchronous cancellation and OpenAPI paths. No live funds move.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test marketplace_http -- --include-ignored
```

Use a disposable PostgreSQL database with schema-creation permissions. Tests
create isolated schemas and clean them up on success. Migration
`0006_marketplace_reads.sql` adds pagination indexes. No dependencies were added.
