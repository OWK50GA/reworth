-- Persist before external RPC. No plaintext settlement secret is stored here.
-- Application trade integration/FK is deferred until the trade service exists.
CREATE TABLE fiber_payments (
    id uuid PRIMARY KEY,
    trade_id uuid NOT NULL UNIQUE,
    amount_shannons text NOT NULL CHECK (amount_shannons ~ '^[1-9][0-9]{0,19}$'),
    payment_hash text NOT NULL UNIQUE,
    rpc_url text NOT NULL,
    currency text NOT NULL CHECK (currency IN ('Fibb', 'Fibt', 'Fibd')),
    invoice_address text,
    last_status text CHECK (last_status IN ('Open', 'Received', 'Paid', 'Cancelled', 'Expired')),
    expiry_seconds bigint NOT NULL CHECK (expiry_seconds > 0),
    final_expiry_delta_ms bigint NOT NULL CHECK (final_expiry_delta_ms >= 57600000 AND final_expiry_delta_ms <= 1209600000),
    created_at timestamptz NOT NULL DEFAULT now()
);
