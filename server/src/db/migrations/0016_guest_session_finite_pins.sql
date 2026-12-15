UPDATE guest_sessions
SET expires_at = clock_timestamp() + interval '100 years'
WHERE expires_at = 'infinity'::timestamptz;
