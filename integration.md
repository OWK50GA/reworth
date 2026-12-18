# Reworth frontend integration guide

This guide describes the backend currently available to the mobile frontend.
The mobile app still has a local demo data layer, so API integration should be
introduced behind a typed client and explicit loading/error states.

## Local setup

From `server/`:

```bash
mkdir -m 700 -p .secrets
(umask 077; set -o noclobber; openssl rand -hex 32 > .secrets/fiber_settlement_key)
cargo run
```

The server needs PostgreSQL, Redis, a private `.env`, and a `JWT_ACCESS_SECRET`
of at least 32 bytes. Keep the Fiber settlement key unchanged after the first
payment is created.

The default API URL is `http://127.0.0.1:3001`. Android emulators commonly use
`http://10.0.2.2:3001`; physical devices need the development machine's LAN
address. Keep this in the app configuration layer, not screen components.

The server logs `Reworth server started` after HTTP binding and serves:

- `GET /health`
- `GET /health/ready`
- `GET /api-docs`
- `GET /openapi.json`

Swagger is the authoritative route/schema reference.

## API client rules

Use one typed API client. It should attach `Authorization: Bearer <token>` to
protected requests, preserve `Location` headers, represent UUIDs as strings,
and keep CKB amounts as decimal strings. Do not convert shannons to JavaScript
numbers.

Retry timed-out listing or checkout requests with the same `Idempotency-Key` and
the same body. Treat `503` and `unresolved: true` as unknown/reconciling states,
not proof that a payment failed. Errors have this shape:

```json
{"message":"...","status":"409"}
```

## Authentication

```http
POST /v1/auth/register
POST /v1/auth/login
GET /v1/me
```

Register and login accept:

```json
{"email":"alice@example.com","password":"a sufficiently long password"}
```

The session response contains `user`, `access_token`, `token_type: "Bearer"`,
and `expires_in: 900`. The current backend has no refresh tokens, password
reset, email verification, MFA, or logout revocation. Seller and buyer IDs are
always taken from the authenticated token, never the request body.
Passwords must contain at least 6 characters and no more than 128 UTF-8 bytes.

## Onboarding contract (Steps 1–3)

Onboarding explains the product before asking for preferences. The backend
persists the current onboarding version and status per account.

Use four short cards or screens with this copy:

1. **Passes** — “A Pass is a prepaid service, ticket, membership, subscription,
   or credit that you can use later.”
2. **Offers** — “An Offer is a Pass someone has made available for another
   member to buy.”
3. **Resale** — “Resale lets you transfer an eligible Pass you own to someone
   else through Reworth. The seller’s access is changed only after the payment
   flow is confirmed.”
4. **Redemption** — “Redemption is using a Pass. A redeemed Pass cannot be used
   again in this MVP.”

Do not mention Fiber, CKB, invoices, preimages, TLCs, or blockchain during this
introduction. Those are implementation details, not consumer actions.

The onboarding screen must provide:

- `Continue` to move through the explanation cards.
- `Skip` on every card.
- A final `Finish` action after the last card.
- A visible progress indicator.
- A later `Review how Reworth works` action in Profile/Settings.

Skipping is a valid outcome. It must not block browsing Offers or opening shared
Offer links. The app should not repeatedly show onboarding after a user skips
the current version.

The frontend should model these states:

```text
not_started → in_progress → completed
                 └────────→ skipped
```

The future persistence contract is versioned:

```json
{
  "version": 1,
  "status": "completed"
}
```

Allowed statuses are `not_started`, `in_progress`, `completed`, and `skipped`.
`version` identifies the explanation set the user saw. A future onboarding
version may be shown again without invalidating the user's saved preferences.
The server must derive the user identity from the access token; the client must
not send `user_id`.

After onboarding, collect only basic optional preferences:

```json
{
  "city": "Lagos",
  "timezone": "Africa/Lagos",
  "currency": "NGN",
  "categories": ["fitness", "coworking", "events"],
  "merchant_ids": [],
  "minimum_price": "0",
  "maximum_price": "500000",
  "availability_alerts_enabled": true,
  "push_alerts_enabled": true,
  "email_alerts_enabled": false,
  "quiet_hours_start": "22:00",
  "quiet_hours_end": "07:00"
}
```

Every preference is optional. The frontend must allow the user to continue
without selecting a city, category, merchant, price range, or notification
channel. Do not ask for notification permission during the explanatory cards;
ask at the point where the user enables alerts, and explain why permission is
needed.

Preferences must be editable later. Local guest choices may be held locally,
but after login they should be merged deliberately with the server record rather
than silently overwriting it. The server exposes:

```text
GET /v1/me/onboarding
PUT /v1/me/onboarding
GET /v1/me/preferences
PUT /v1/me/preferences
GET /v1/me/saved-searches
POST /v1/me/saved-searches
PUT /v1/me/saved-searches/<search_id>
DELETE /v1/me/saved-searches/<search_id>
```

`GET` lazily creates an account's default record. `PUT` replaces the complete
record and is idempotent. Onboarding `version` must be greater than zero;
preference fields are validated and unknown JSON fields are rejected. Times use
`HH:MM`, prices are non-negative decimal strings, and `currency` is a three
letter uppercase code. A `422` response means the client should show the
validation message and preserve the user's entered values. Keep the onboarding
UI behind a small adapter so local guest state can later be merged deliberately
with these authenticated records.

Saved searches are the durable form of an availability preference. A saved
search stores its own optional city, currency, categories, merchants, price
range, `availability_only`, and `enabled` values. Use one when the user wants
to be alerted when matching Offers become available. The list endpoint returns
the authenticated user's searches only; search IDs must never be accepted from
another account. Creating and updating a search uses this shape:

```json
{
  "name": "Lagos fitness",
  "city": "Lagos",
  "currency": "NGN",
  "categories": ["fitness"],
  "merchant_ids": [],
  "minimum_price": "0",
  "maximum_price": "500000",
  "intended_redemption_at": "2027-01-15T10:00:00Z",
  "availability_only": true,
  "enabled": true
}
```

The current backend persists the preference and search definitions. Notification
delivery and matching workers are a later step; the mobile app should still let
users create, edit, disable, and delete searches now.

### In-app notifications

The in-app inbox is available independently of push notifications. Account
users authenticate with Authorization; guest buyers use the guest secret
returned by POST /v1/guest/session:

```text
GET  /v1/me/notifications?limit=20&after=<cursor>
POST /v1/me/notifications/<notification_id>/read
POST /v1/me/notifications/read-all
```

```http
X-Guest-Session: <guest_session>
```

Send exactly one of the two credentials. A guest feed is limited to checkout
and payment updates for that guest session; saved-search, recommendation, and
merchant notifications remain account-only. Guest notification kinds currently
include payment_required, payment_received, checkout_completed,
checkout_cancelled, and checkout_unresolved. A guest session can mark one
notification or all visible notifications as read. The mobile app may cache
these notifications on the device so they remain visible while offline; the
server remains the source of truth when the session is available.

For device persistence, save the notification ID and the payload returned by
the server in protected device storage. Local copies are a presentation cache,
not proof that payment was received. The app may save or unsave them locally
while offline. Once a connection is available, send saved IDs to
POST /v1/me/notifications/sync:

```json
{"notification_ids":["<notification UUID>"]}
```

The response contains the server-confirmed saved notifications and
`rejected_ids`. Only remove a pending local save after the server confirms it.
To clear a server-side saved marker, call
DELETE /v1/me/notifications/<notification_id>/saved.

The feed response contains `items`, `next_cursor`, and `unread_count`. Each item
contains a stable ID, kind, title, body, structured `data`, `read_at`, `saved`,
and `created_at`. Notification creation is backend-internal; the mobile client only
reads and acknowledges notifications. Push delivery is intentionally deferred
until after the hackathon.

`intended_redemption_at` is optional and uses RFC3339. When supplied, an Offer
whose redemption window contains that timestamp receives full date credit. A
nearby date receives partial credit (up to two weeks away); a distant or
missing redemption window receives no date credit. This lets users find useful
alternatives while still prioritizing Offers they can use on the intended date.

Offer descriptive data is versioned separately from settlement state. Each
metadata version includes the title, description, merchant display JSON, city,
currency, categories, redemption instructions, restrictions, and redemption
window. It may also contain ordered `media` items with client-safe URLs and
alt text. The settlement listing identity and expiry remain stable; publishing
a metadata revision creates the next metadata version. Merchant display data is
not a registered merchant profile and `verified` is only true when set by
trusted backend provisioning.

The metadata persistence model is introduced by migration `0009_offer_metadata`
and is exposed to backend code through the replaceable
`OfferMetadataStore`. The matcher receives `Listing` plus the selected metadata
version and converts them into its normalized `OfferFacts` input. Metadata
versions are backend-owned; the mobile client should display the selected
metadata but must not choose a version for settlement.

### Offer ranking and availability alerts

Reworth uses one explainable ranking function for both discovery and alerts. It
does not require every saved-search field to match. Unspecified fields are
ignored, and the remaining criteria contribute to a normalized score from 0 to
100:

| Signal | Weight |
| --- | ---: |
| Merchant match | 40 |
| Category overlap | 25 |
| City match | 20 |
| Price proximity | 15 |

Currency mismatches, expired Offers, unavailable entitlements, disabled saved
searches, and the user's own Offers are excluded. Price proximity gives partial
credit to an Offer just outside the preferred range, so the results remain
useful when exact inventory is scarce.

Discovery uses a score threshold of `40` and returns the highest-ranked results
up to the requested page size. Availability alerts use the same score but a
higher threshold of `75`. This keeps browsing broad while making alerts more
selective without maintaining two different matching systems. The backend must
deduplicate alerts by `(saved_search_id, listing_id)`, respect notification
channels and quiet hours, and defer rather than discard a match during quiet
hours.

The shared scorer is implemented in `server/src/matching.rs` and currently has
unit coverage for exact matches, partial matches, safety exclusions, ranking,
and result caps. Public listing responses now include the latest Offer metadata
when it exists. Matching and notification workers remain a later integration
step; saved-search persistence does not yet imply that alerts are being
delivered.

## Browse Offers and Passes

Use **Pass** for an owned transferable service and **Offer** for a marketplace
listing in consumer-facing copy. The backend retains the technical terms
entitlement and listing internally.

```http
GET /v1/listings?limit=20
GET /v1/listings?limit=20&after=<next_cursor>
GET /v1/listings/<listing_id>
GET /v1/listings/<listing_id>/metadata
GET /v1/listings/<listing_id>/metadata?version=2
GET /v1/me/entitlements
GET /v1/me/entitlements?limit=20&after=<next_cursor>
GET /v1/entitlements/<entitlement_id>
```

Each owned Pass contains `id`, `status`, and nullable `listing_id`. The listing
ID remains present when its Offer has expired or sold, because each Pass can
have only one listing record. Only the current owner can read these responses.

### Shareable Offer links

Every public Offer response includes a relative canonical share route:

```json
{"share_url":"/offers/<listing_id>"}
```

The mobile client prepends the configured public app origin and shares the
resulting HTTPS URL, for example `https://reworth.app/offers/<listing_id>`.
Configure Android App Links and iOS Universal Links for `/offers/*`; the web
fallback should use the same path and call `GET /v1/listings/<listing_id>`.

Opening a link does not require authentication. Viewing a public Offer is
public, and checkout may use either an account token or a guest session created
with POST /v1/guest/session. Saved searches, personalized alerts, account
recovery, and seller operations remain account-only. The API response contains
public Offer data only. Expired, sold, unavailable,
or missing Offers should render a terminal state rather than exposing payment,
Fiber, credential, or seller-private information.

Collection responses contain `items` and nullable `next_cursor`. Limits are
1–100. Public results exclude expired, reserved, sold, redeemed, or otherwise
invalid inventory. An entitlement belonging to another user is hidden.

Amounts remain decimal strings in native CKB shannons; the mobile client should
format them for display without treating them as JavaScript numbers. Listing
responses include `status`, `listed_at`, a top-level `pass` object, and a
nullable `metadata` object containing the latest descriptive fields. Read
`pass.remaining` directly from the response; it is present even when
`metadata` is null. A completed sale decrements `pass.remaining` atomically with the
ownership transfer. The
listing `expires_at` value is the purchase/listing expiry; it does not claim a
verified expiry for the underlying Pass. The metadata endpoint returns the
latest version by default or a requested positive version.

Media URLs are emitted only when `MEDIA_PUBLIC_BASE_URL` is configured. The
database stores object keys, while clients receive resolved URLs; clients must
not construct storage URLs from internal keys. Uploading media is not a public
endpoint yet and remains a controlled provisioning operation.

## Create an Offer

```http
POST /v1/listings
Authorization: Bearer <seller token>
Idempotency-Key: <new nonzero UUID>
Content-Type: application/json
```

```json
{
  "entitlement_id":"<owned entitlement UUID>",
  "amount_shannons":"1000000",
  "expires_at":"<future RFC3339 timestamp>"
}
```

Replace the placeholder with a timestamp in the future when sending the request;
an already-past expiry makes the Offer unavailable.

The idempotency UUID becomes the listing ID. Reuse it on timeout; changed
parameters with the same key conflict. Owned Pass responses include nullable
`listing_id`, and keep it after an Offer expires or sells. There is no public
entitlement provisioning endpoint, so test inventory for this older endpoint
must be provisioned by a controlled backend setup.

### Merchant demo publishing

The mobile seller flow can create a unit-based Pass and its first Offer in one
authenticated request. This is an MVP publishing shortcut; it does not register
a merchant organization or verify the merchant with an external provider.

```http
POST /v1/merchant/offers
Authorization: Bearer <seller token>
Idempotency-Key: <new nonzero UUID>
Content-Type: application/json
```

```json
{
  "title": "Seven gym sessions",
  "description": "Seven remaining sessions at Form Studio.",
  "categories": ["fitness"],
  "merchant": {
    "name": "Form Studio",
    "location": "Lekki Phase 1, Lagos"
  },
  "city": "Lagos",
  "currency": "NGN",
  "unit": "sessions",
  "remaining": 7,
  "amount_shannons": "1000000",
  "expires_at": "2027-01-28T00:00:00Z",
  "redemption": "Present your Reworth Pass at reception.",
  "restrictions": "Valid at the Lekki studio only.",
  "redemption_start_at": null,
  "redemption_end_at": null
}
```

The server creates the entitlement, initial credential, listing, and metadata
version atomically. The response is the normal public listing response with a
share URL. Reuse the same `Idempotency-Key` and body after a timeout; changing
any listing or descriptive field with the same key conflicts. Merchant display
data is stored as Offer JSONB and is unverified (`verified` is always false for
this endpoint). Redemption timestamps must be RFC3339 values with an explicit
timezone; either bound can be omitted. Media upload is separate; the mobile
client omits media until a controlled upload has produced an object key.

## Checkout and payment progress

Pseudonymous checkout is supported through a guest session. Create one before
starting a guest checkout:

```http
POST /v1/guest/session
```

The response contains a session ID, a one-time `guest_session` secret, and its
expiry. Store the secret in protected device storage and send it on buyer trade
requests:

```http
X-Guest-Session: <guest_session>
```

Guest and account credentials are mutually exclusive. Sellers and entitlement
management remain account-only. Guest sessions are recognized pseudonymously;
the raw secret is not persisted by the server. Losing both the device secret
and any future recovery artifact means the guest cannot recover the checkout.

Guest-session persistence also records meaningful-activity counters, adaptive
expiry inputs, active transaction count, and eventual account linkage. The
current policy defines a 7-day initial/minimum inactivity window and a 90-day
maximum window. Expiry is calculated from meaningful transaction activity and
consistency over time; ordinary browsing will not reset the session. Active
transaction pinning is represented by
`active_transaction_count` and will prevent expiry while a trade is unresolved.

When a guest signs in or creates an account, keep the guest secret and call:

```http
POST /v1/guest/session/link
Authorization: Bearer <account token>
X-Guest-Session: <guest_session>
```

This operation is idempotent. It associates the guest session with the account,
moves its eligible notification history to the account inbox, removes duplicate
events already present in that inbox, and keeps trades and their audit records
unchanged. If the guest still has an active trade, the session remains pinned
until that trade reaches a terminal state.

An idle guest session can be explicitly revoked:

POST /v1/guest/session/revoke
X-Guest-Session: <guest_session>

Revocation returns `409` while a checkout is active. Invalid and revoked
sessions use a generic error response.

```http
POST /v1/trades
Authorization: Bearer <buyer token>
Idempotency-Key: <new nonzero UUID>
Content-Type: application/json
```

For guest checkout, omit Authorization and send the guest secret instead:

```http
POST /v1/trades
X-Guest-Session: <guest_session>
Idempotency-Key: <new nonzero UUID>
Content-Type: application/json
```

```json
{"listing_id":"<listing UUID>","expected_amount_shannons":"1000000"}
```

The normal response is `202 Accepted` with a `Location` header. Poll:

```http
GET /v1/trades/<trade_id>
Authorization: Bearer <buyer or seller token>
```

Guest buyers use X-Guest-Session for the same trade and cancellation routes.

Statuses are:

```text
creating_invoice → awaiting_payment → settling → completing → completed
                                 ↘ cancelling → cancelled
```

Only the buyer receives `payment_request`, and only while awaiting payment.
Reworth currently creates/settles the recipient-side Fiber invoice; it does not
fund a wallet, initiate payer-side payment, or convert fiat.

## Cancellation

```http
POST /v1/trades/<trade_id>/cancel
Authorization: Bearer <buyer token>
```

Cancellation is asynchronous. `202` with `cancellation_requested: true` means
the request was recorded, not that funds are released. Poll until `cancelled`.
Once settlement is chosen, cancellation returns `409`.

## Redemption

```http
POST /v1/entitlements/<entitlement_id>/redeem
Authorization: Bearer <owner token>
```

Guest buyers omit Authorization and send:

```http
POST /v1/entitlements/<entitlement_id>/redeem
X-Guest-Session: <guest_session>
```

The body is empty. A successful response returns the Pass with
`status: "redeemed"`; a second attempt returns `409`. Do not display the
internal `credential_id` as a QR code or merchant credential. Merchant operator
redemption and external provider verification are not implemented.

## Current demo boundary

The backend tests use fake Fiber endpoints and simulated payment rails. The
production server constructs the real adapter, but funded-node validation is
still separate. The mobile app does not call these routes by default.

Keep the local demo layer until the API client supports loading, empty,
authentication-error, payment-pending, reconciling, cancellation, and server
error states for each screen.

## Guest cleanup and recovery

Guest sessions are cleaned up in the background after expiry or revocation when
no transaction is pinned. Active transactions are never removed by cleanup.
Terminal guest notifications are retained for 30 days; account-linked
notifications are retained by the account inbox. If a device loses its guest
secret, the server cannot recover that pseudonymous session.

## Frontend naming and state mapping

| Backend | Consumer wording | Suggested UI state |
| --- | --- | --- |
| Entitlement | Pass | owned, reserved, sold, redeemed |
| Listing | Offer | available, expired, unavailable |
| Trade | Purchase | creating, awaiting_payment, settling, completed, cancelled |
| `unresolved` | Payment needs checking | reconciling |
| Credential | Internal redemption record | never expose directly |

Keep this mapping in the API/data layer instead of scattering backend names
through screen components.
