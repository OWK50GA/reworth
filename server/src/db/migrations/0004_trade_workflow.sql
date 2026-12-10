CREATE TABLE listings (
    id uuid PRIMARY KEY,
    entitlement_id uuid NOT NULL REFERENCES entitlements(id),
    seller_id uuid NOT NULL,
    amount_shannons numeric(20,0) NOT NULL CHECK (amount_shannons > 0 AND amount_shannons <= 18446744073709551615),
    expires_at timestamptz NOT NULL,
    status text NOT NULL CHECK (status IN ('active', 'reserved', 'sold')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX one_listing_per_entitlement ON listings(entitlement_id);

-- Separate purchase workflow from the existing reservation trade record.
CREATE TABLE trade_workflows (
    trade_id uuid PRIMARY KEY REFERENCES trades(id),
    listing_id uuid NOT NULL REFERENCES listings(id),
    payment_id uuid NOT NULL UNIQUE,
    amount_shannons numeric(20,0) NOT NULL CHECK (amount_shannons > 0 AND amount_shannons <= 18446744073709551615),
    phase text NOT NULL CHECK (phase IN ('creating', 'waiting', 'settling', 'completing', 'completed', 'cancelling', 'cancelled')),
    reservation_expires_at timestamptz NOT NULL,
    cancel_requested boolean NOT NULL DEFAULT false,
    invoice_address text,
    unresolved boolean NOT NULL DEFAULT false,
    attempts bigint NOT NULL DEFAULT 0,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_token uuid,
    lease_until timestamptz,
    CHECK ((lease_token IS NULL) = (lease_until IS NULL))
);
CREATE INDEX trade_work_due ON trade_workflows(next_attempt_at)
    WHERE phase NOT IN ('completed', 'cancelled');
