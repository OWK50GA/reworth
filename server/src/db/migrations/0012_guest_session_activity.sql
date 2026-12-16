ALTER TABLE guest_sessions
    ADD COLUMN last_meaningful_activity_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN activity_count bigint NOT NULL DEFAULT 0 CHECK (activity_count >= 0),
    ADD COLUMN activity_score integer NOT NULL DEFAULT 0 CHECK (activity_score >= 0),
    ADD COLUMN consistency_score integer NOT NULL DEFAULT 0 CHECK (consistency_score >= 0),
    ADD COLUMN active_transaction_count integer NOT NULL DEFAULT 0 CHECK (active_transaction_count >= 0),
    ADD COLUMN linked_user_id uuid REFERENCES users(id) ON DELETE SET NULL,
    ADD COLUMN linked_at timestamptz;
CREATE INDEX guest_sessions_linked_user_idx ON guest_sessions (linked_user_id) WHERE linked_user_id IS NOT NULL;
