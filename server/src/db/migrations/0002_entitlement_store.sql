-- Storage contracts only. Identity/auth, listings/prices and Fiber payment
-- persistence will get migrations alongside their application contracts.
CREATE TABLE entitlements (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL,
    status text NOT NULL CHECK (status IN ('available', 'reserved', 'sold', 'redeemed')),
    reservation_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'reserved') = (reservation_id IS NOT NULL))
);

CREATE TABLE trades (
    id uuid PRIMARY KEY,
    entitlement_id uuid NOT NULL REFERENCES entitlements(id),
    seller_id uuid NOT NULL,
    buyer_id uuid NOT NULL,
    status text NOT NULL CHECK (status IN ('reserved', 'released', 'completed')),
    credential_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (seller_id <> buyer_id),
    CHECK ((status = 'completed') = (credential_id IS NOT NULL))
);
CREATE UNIQUE INDEX one_reserved_trade_per_entitlement
    ON trades(entitlement_id) WHERE status = 'reserved';
ALTER TABLE entitlements ADD CONSTRAINT entitlement_reservation_fk
    FOREIGN KEY (reservation_id) REFERENCES trades(id);

CREATE TABLE credentials (
    id uuid PRIMARY KEY,
    entitlement_id uuid NOT NULL REFERENCES entitlements(id),
    owner_id uuid NOT NULL,
    active boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX one_active_credential_per_entitlement
    ON credentials(entitlement_id) WHERE active;
ALTER TABLE trades ADD CONSTRAINT trade_credential_fk
    FOREIGN KEY (credential_id) REFERENCES credentials(id);

CREATE TABLE redemptions (
    credential_id uuid PRIMARY KEY REFERENCES credentials(id),
    entitlement_id uuid NOT NULL UNIQUE REFERENCES entitlements(id),
    owner_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Durable transfer notification, committed with ownership and credentials.
-- Dispatch, retries, and payment commands belong to the application worker.
CREATE TABLE outbox_events (
    id uuid PRIMARY KEY,
    trade_id uuid NOT NULL REFERENCES trades(id),
    kind text NOT NULL,
    payload jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz,
    UNIQUE (trade_id, kind)
);
CREATE INDEX pending_outbox_events ON outbox_events(created_at) WHERE published_at IS NULL;
