ALTER TABLE notifications
    ADD COLUMN saved_at timestamptz;

CREATE INDEX notifications_saved_feed_idx
    ON notifications (user_id, id DESC)
    WHERE saved_at IS NOT NULL AND user_id IS NOT NULL;

CREATE INDEX notifications_guest_saved_feed_idx
    ON notifications (guest_session_id, id DESC)
    WHERE saved_at IS NOT NULL AND guest_session_id IS NOT NULL;
