# Fiber payment adapter

`src/adapters/fiber.rs` implements the recipient-side `PaymentRail` over real
HTTP JSON-RPC. `0003_fiber_payments.sql` persists payment intents before RPC,
invoice addresses, and monotonic invoice observations in PostgreSQL. Startup's
existing migration runner picks up this migration. The adapter itself adds no HTTP endpoints. Phase 5 provides the trade service;
Phase 6 Step 2 wires it and its workers into startup. See [Startup notes](startup.md).

## Construction

After migrations, construct `FiberPaymentRail` and inject it as
`Arc<dyn PaymentRail>`:

```rust
use std::{sync::Arc, time::Duration};
use server::{adapters::fiber::{FiberOptions, FiberPaymentRail}, ports::PaymentRail};

// settlement_key: [u8; 32], loaded securely from a dedicated secret file/manager.
// It must be random, backed up, and stable across restarts.
let rail: Arc<dyn PaymentRail> = Arc::new(FiberPaymentRail::new(
    pool.clone(),
    FiberOptions {
        rpc_url: config.fiber_rpc_url.clone(),
        currency: config.fiber_currency.clone(),
        invoice_expiry_seconds: config.fiber_invoice_expiry_seconds,
        final_expiry_delta_ms: config.fiber_final_expiry_delta_ms,
        rpc_timeout: Duration::from_secs(10),
    },
    settlement_key,
    None, // optional bearer token for an authenticated RPC proxy
)?);
```

Secret loading and app wiring are explicit caller responsibilities; no fallback
key is generated. RPC timeout is HTTP request time, distinct from payment/TLC
expiry. The optional bearer token does not configure authentication on Fiber.
RPC redirects are disabled and credentials in URLs are rejected. Use a local
node or a protected remote RPC endpoint.

## Payment and recovery behavior

1. Persist the ID, trade ID, amount, node endpoint, hash, currency and expiry
   settings before calling Fiber. A trade has one payment intent in this slice.
2. Derive a stable 32-byte preimage with HMAC-SHA256, using a dedicated 32-byte
   secret key and a domain-separated payment UUID. Its SHA256 hash identifies
   the hold invoice. The database never stores the plaintext preimage.
3. Look up the hash before creating. Request `new_invoice` with the payment hash,
   `hash_algorithm: "sha256"`, hex quantities, and MPP disabled. Native CKB only.
4. Read back the invoice after creation, including ambiguous responses. Verify
   its hash, amount, currency, hash algorithm and absence of a UDT asset.
5. `settle` requires Received, submits the preimage, and reads back status.
   An acknowledgement is not proof of payment: Received may still be returned.
   Only Paid maps to Settled. Reconciliation must continue until terminal.
6. `cancel` permits Open/Received; retries of Cancelled succeed. Settled payments
   cannot be cancelled. This is not a refund or a seller payout.

Timeouts and unrecognized errors become `Unavailable`, unless readback confirms
the mutation. They never imply failure/unpaid. Conflicting retries and key/node
changes return `Conflict`. Unknown local IDs return `NotFound`; an existing
intent missing on the node returns `Unavailable` from `invoice`.

Once an invoice has been observed, `create_invoice` refuses to recreate it if
it disappears. Persisted status observations reject regressions. This does not
replace Fiber node backups: if both node invoice data and the first response
are lost before an observation is persisted, the application cannot distinguish
an invoice never created from lost node state. Keep the node's durable store.

Key rotation requires a deliberate migration/keyring design; replacing the key
in place makes existing intents fail binding checks. Losing the key prevents
settlement of outstanding holds. Existing persisted invoice settings survive
runtime default changes. Replacing/changing node URLs also needs an explicit
migration. Production secrets are not logged and the adapter has no Debug impl.

The `ring` 0.17.14 crate was already in Cargo.lock transitively; it is now a direct
dependency for its HMAC/SHA256 implementation. No new package version was added.

## Source contract

Inspected local official Fiber checkout at revision
`04e091b08953368aa5ee977f562ad628c3000ff4` (not a claim about latest upstream):

- `crates/fiber-json-types/src/invoice.rs`: `NewInvoiceParams`,
  `GetInvoiceResult`, `SettleInvoiceParams`, `CkbInvoiceStatus`, `HashAlgorithm`.
- `crates/fiber-lib/src/rpc/invoice.rs`: `new_invoice`, `get_invoice`,
  `cancel_invoice`, `settle_invoice` implementations.
- `crates/fiber-lib/src/rpc/utils.rs`: `rpc_error`. Missing invoice detection is
  deliberately pinned to code -32000/message `invoice not found`; unknown errors
  fail closed as Unavailable.
- `crates/fiber-types/src/invoice.rs`: `HashAlgorithm::Sha256` hashing.

The supported final TLC delta range is 57,600,000 to 1,209,600,000 milliseconds
at this revision. Invoice expiry is seconds. Unpaid invoice expiry is not held
TLC expiry; the adapter does not implement a timeout worker or assume release
of held funds from elapsed invoice expiry.

## Validation

On 2026-12-08: five Fiber HTTP contract tests, six PostgreSQL adapter tests,
and 15 library/memory tests passed. Rust/Cargo 1.95.0, PostgreSQL 16.15,
reqwest 0.12.28 and ring 0.17.14. Existing health/config warnings remain.

Tests in `tests/fiber_adapter.rs` run a clearly fake Fiber HTTP endpoint with
real PostgreSQL persistence. They cover hold/settle, restart via a new adapter,
conflicting IDs, changed keys, cancellation before/after receipt, expiry mapping,
missing node state, malformed responses, pending settlement acknowledgements,
ambiguous errors and real HTTP response timeouts after a mutation was applied.

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test fiber_adapter --test postgres_store -- --ignored
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --lib --test phase2
```

Use a disposable database with schema-creation permissions. Tests create unique
schemas and clean them up on success. Offline execution needs cached packages.

No live Fiber payment was run for this implementation. Earlier research tests
do not establish live compatibility of this new SHA256 adapter. Before marking
Phase 4 fully validated, run it against the pinned funded nodes: create a hold,
pay from a second node, observe Received, settle and verify Paid/payer Success;
repeat cancellation and restart recovery. The existing node/channel/funding
requirements still apply. There is no buyer payment initiation, fiat funding,
seller payout, merchant transfer enforcement, or cross-system atomic settlement
in this adapter.

## Live public-testnet check (2026-12-14)

The documented public testnet RPC `http://18.163.221.211:8227` responded as
Fiber node2, version `0.11.0-rc2`, with 29 channels and 22 peers. A real
0.00001 CKB (`0xf4240` shannon) SHA-256 hold invoice was accepted with the same
parameters used by this adapter:

- currency `Fibt`
- payment hash supplied externally
- `hash_algorithm: sha256`
- invoice expiry `0x258` (600 seconds)
- final TLC expiry `0x36ee800` (57,600,000 ms)
- `allow_mpp: false`

`get_invoice` returned the invoice as `Open`, with the expected hash, amount,
currency, SHA-256 attribute, and payee key. This confirms live invoice creation
and readback compatibility against that public node.

The same public RPC returned `Access forbidden` for both `send_payment` and
`cancel_invoice`. Therefore it cannot provide the independent payer or receiver
control needed for an end-to-end Reworth settlement test. No funds moved. The
invoice was not cancelled through that endpoint and should expire according to
its 600-second invoice expiry. The public IP is an example endpoint, not a
stable service guarantee; use a self-hosted funded payer/receiver pair or an
authorized hosted node for the remaining validation.
