# Phase 6, Step 5: controlled entitlement redemption

Step 5 implements redemption for the initial scope: an entitlement whose access
Reworth already controls. The authenticated current owner redeems it directly;
the server looks up the active credential and consumes it atomically. No bearer
redemption code is exposed.

```http
POST /v1/entitlements/{entitlement_id}/redeem
Authorization: Bearer <owner access token>
```

The request has no body. On success it returns 200 with the entitlement ID and
`status: "redeemed"`. It returns 403 for another account, 404 for a missing
resource, 409 when already redeemed/reserved/expired, and 503 when storage is
unavailable. Responses use `Cache-Control: no-store`.

PostgreSQL performs the operation atomically: lock the entitlement, verify its
owner and lifecycle, lock the active credential, revoke it, mark the entitlement
redeemed, and insert the redemption record in one transaction. A concurrent
redemption has one winner. A second request cannot reactivate the credential or
insert a second redemption. The in-memory adapter implements the same port.

The endpoint does not accept `credential_id`, `owner_id`, merchant IDs, or
arbitrary codes. The credential UUID remains internal metadata. This is a
Reworth-controlled redemption path. Merchant operator redemption and external
provider verification require a separate merchant authorization/integration
contract and remain deferred.

Validation on 2026-12-12: 62 tests passed, including the redemption HTTP test,
using real PostgreSQL with simulated/fake payments. No live Fiber funds moved
and no merchant API was called.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-step5-target cargo test --locked --offline --test marketplace_http -- --include-ignored
```
