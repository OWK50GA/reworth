ALTER TABLE notifications
    ALTER COLUMN user_id DROP NOT NULL,
    ADD COLUMN guest_session_id uuid REFERENCES guest_sessions(id) ON DELETE CASCADE,
    ADD COLUMN trade_id uuid REFERENCES trades(id) ON DELETE SET NULL,
    ADD COLUMN dedupe_key text,
    ADD CONSTRAINT notifications_one_recipient CHECK ((user_id IS NOT NULL) <> (guest_session_id IS NOT NULL));
CREATE UNIQUE INDEX notifications_dedupe_idx ON notifications (dedupe_key) WHERE dedupe_key IS NOT NULL;
CREATE INDEX notifications_guest_feed_idx ON notifications (guest_session_id, id DESC) WHERE guest_session_id IS NOT NULL;
