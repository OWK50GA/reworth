# Guest checkout security and abuse controls
Guest checkout remains pseudonymous. These controls limit abuse without requiring an account or changing Fiber settlement.
## Request identity
The limiter keys the peer IP and, when present, a SHA-256 hash of the guest or account credential. Raw credentials never enter Redis or logs. Forwarded addresses are trusted only for peers in TRUSTED_PROXY_IPS. Health endpoints bypass Redis.
## Configurable limits
All values are requests per RATE_LIMIT_WINDOW_SECONDS (60 seconds by default). Guest session creation uses GUEST_SESSION_RATE_LIMIT (5). Trade creation uses GUEST_TRADE_RATE_LIMIT (5) per credential and GUEST_TRADE_IP_RATE_LIMIT (20) per IP. Polling uses GUEST_POLL_RATE_LIMIT (60) and GUEST_POLL_IP_RATE_LIMIT (120). Cancellation uses GUEST_CANCEL_RATE_LIMIT (10) and GUEST_CANCEL_IP_RATE_LIMIT (30). Notification operations use NOTIFICATION_RATE_LIMIT (30) and NOTIFICATION_IP_RATE_LIMIT (60).
The limiter returns 429 with Retry-After. Redis failures remain 503; the server does not silently fail open.
## Checkout abuse controls
Idempotency-Key is a non-zero UUID and the durable trade identity. A retry with the same key must have the same buyer, listing, and amount. Conflicting retries return 409 and cannot create another reservation or payment.
Each guest session is limited to GUEST_MAX_ACTIVE_TRADES unresolved trades (3 by default). The quota and reservation pin use the guest row lock, so concurrent requests cannot bypass the limit. Terminal trades remove the pin; pinned sessions cannot expire or be revoked.
Checkout-start activity uses a unique session/trade/kind record, so idempotent retries do not inflate activity.
Guest trade access is scoped to the session UUID. A guest requesting another session's trade receives a generic 404; seller authorization remains unchanged.
## Session controls
Guest secrets are 256-bit random values and only SHA-256 hashes are stored. POST /v1/guest/session/revoke revokes an idle session. Revocation returns 409 while a checkout is active. Invalid, expired, and revoked sessions use generic errors. Secrets must stay in protected device storage and never appear in shareable URLs.
## Verification and deferred friction
Unit tests cover proxy trust and credential hashing. PostgreSQL integration coverage covers migration, notification ownership, cleanup pinning, and session lifecycle. CAPTCHA and device fingerprinting remain deferred until measured abuse justifies the friction.
