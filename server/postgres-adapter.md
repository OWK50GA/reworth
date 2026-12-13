# PostgreSQL storage adapter

`PostgresStore` implements `EntitlementStore` and `CredentialStore` using the
existing SQLx `PgPool`. No dependencies were added. Startup already runs
`src/db/migrations`, including `0002_entitlement_store.sql` on the next launch.
The migration was tested only on an isolated database, not the app database.

Construction at the eventual application-service wiring boundary:

```rust
use std::sync::Arc;
use server::{adapters::postgres::PostgresStore, ports::{CredentialStore, EntitlementStore}};

// pool: sqlx::PgPool, after migrations have run
let store = Arc::new(PostgresStore::new(pool.clone()));
let entitlements: Arc<dyn EntitlementStore> = store.clone();
let credentials: Arc<dyn CredentialStore> = store;
```

No new routes, workers, or AppState fields are introduced in this slice.
`create_available` provisions an already-authorized entitlement and its initial
credential. It does not establish merchant transfer authority or authenticate
the owner. User IDs are opaque UUIDs until the account schema is implemented.

## Transaction guarantees

- Reserve locks the entitlement before checking ownership and availability.
- Trade IDs serve as durable retry keys. Different request parameters conflict.
- Release retries cannot release a subsequent buyer's reservation.
- Complete transfer changes ownership, invalidates old credentials, creates the
  buyer credential, completes the trade, and inserts an outbox event atomically.
- Completion retries return the original issuance snapshot, matching the memory
  adapter. Read `credential` for current validity; replay never reactivates it.
- Redemption consumes the credential and records redemption in one transaction.
- All mutations lock the entitlement first. Database uniqueness constraints
  additionally prevent duplicate active credentials and reservations.
- Database failures map to `Unavailable`, except uniqueness/serialization/deadlock
  conflicts. A commit failure may have an unknown outcome; retry the same request
  ID rather than inventing a new trade. The adapter does not blindly retry writes.

The caller still has to establish payment settlement and merchant authority.
PostgreSQL and Fiber are not one atomic transaction. Outbox dispatch and durable
payment reconciliation remain application-service work. Credentials here are
metadata, not production bearer tokens.

## Validation and rerun

Validated on 2026-12-08 with PostgreSQL 16.15, Rust 1.95.0 and Cargo 1.95.0.
Six real-database tests passed, plus nine existing library tests and six memory
adapter tests. Existing health/config warnings remain. No Fiber calls were made.

Point `TEST_DATABASE_URL` at a disposable PostgreSQL database whose role can
create schemas. Each test creates a unique schema, applies migrations twice to
check repeat startup, and drops its schema on success. A failed test can leave
its isolated schema for debugging. Database tests are explicitly ignored during
ordinary test runs so an absent database is not reported as successful coverage.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test postgres_store -- --ignored
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --lib --test phase2
```

Offline mode requires dependencies to be cached. The connection URL above is
an example: supply the credentials/socket appropriate to your disposable instance.

Tests cover persistence across adapter instances (not a server-crash test),
competing reservations, concurrent completion retries, credential revocation and
redemption, stale release retries, reused trade IDs across entitlements,
redemption racing reservation, and a failure at the final outbox insert that
must roll back every prior transfer write.

## Remaining schema work

This implements the existing Phase 2 storage contracts. It does not finish every
table originally listed under Phase 3: listings/prices and payment persistence
need their application contracts and remain outstanding. The current `trades`
table records reservation lifecycle, not the full payment workflow. Future
migrations should extend it when implementing that workflow. Expiry scheduling,
relisting, authentication, HTTP authorization, and external merchant transfers
are not implemented by this adapter.
