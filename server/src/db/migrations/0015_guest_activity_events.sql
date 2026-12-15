CREATE TABLE guest_activity_events (
    guest_session_id uuid NOT NULL REFERENCES guest_sessions(id) ON DELETE CASCADE,
    trade_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('checkout_started')),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (guest_session_id, trade_id, kind)
);
