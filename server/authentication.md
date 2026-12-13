# Phase 6, Step 1: accounts and authentication

Implemented registration, login and authenticated identity. One user account
can buy and sell. No merchant organization or role hierarchy is introduced.

## HTTP contract

| Method | Path | Result |
| --- | --- | --- |
| POST | `/v1/auth/register` | 201 with user and access token |
| POST | `/v1/auth/login` | 200 with user and access token |
| GET | `/v1/me` | 200 with authenticated user's ID and email |

Register and login accept only this JSON shape:

```json
{"email":"alice@example.com","password":"a sufficiently long password"}
```

The response contains `user: { id, email }`, `access_token`,
`token_type: "Bearer"`, and `expires_in: 900`. Pass the token as
`Authorization: Bearer <access_token>` to `/v1/me` and future protected routes.
Tokens are not accepted from query parameters or cookies. Responses containing
tokens or identity use `Cache-Control: no-store`.

- Emails are trimmed and case-folded to lowercase. The initial validation
  supports ASCII addresses with unquoted local parts and dotted domains.
- Passwords are not trimmed. Minimum 12 characters, maximum 128 UTF-8 bytes.
- The database enforces email uniqueness, including concurrent registrations.
- Duplicate registration returns 409; invalid field values return 422.
- Invalid/missing JSON, unknown fields, or a body over 8 KiB returns 400.
- Wrong passwords, unknown emails, and disabled accounts use the same 401 login
  response. Invalid/missing access tokens return 401 with `WWW-Authenticate`.
- Hash-work saturation returns 429; database/hash failures return 503.
- Existing Redis rate limiting now gives register/login a shared limit of
  10 requests per client IP per 60-second window. Existing proxy trust rules
  still determine that IP. This middleware applies in the full app router.

## Implementation boundaries

- `src/auth.rs`: account types, replaceable `AccountStore` port and `AuthService`.
- `src/adapters/postgres_accounts.rs`: PostgreSQL account implementation.
- `0005_users.sql`: unique email, Argon2 password hash, enabled flag and timestamp.
- `src/handlers/auth.rs`: small HTTP handlers, DTOs and `AuthenticatedUser`.
- `AppState` constructs the account service. `build_app` mounts its routes;
  `main` propagates the fallible state constructor. OpenAPI documents the routes.

Passwords use Argon2id with fresh random salts. Hashing/verification runs through
`spawn_blocking`, bounded to four simultaneous operations per service instance.
Unknown-email login performs comparable hash work rather than skipping it.
Passwords, account hashes and access tokens are not given Debug implementations
or included in request tracing.

Access tokens use HS256 and expire after 15 minutes, with issuer `reworth`,
audience `reworth-api`, UUID subject and `token_use: access`. Validation pins the
algorithm, checks signature/expiry/nbf/issuer/audience and rejects future issuance
or missing claims. There is no clock leeway in this slice. Every protected
request also checks that the account still exists and is enabled.

Future handlers can use `AuthenticatedUser(user)` with AppState to obtain the
validated identity. Seller/buyer IDs must come from that identity, not JSON.
This does not itself implement entitlement/trade route authorization.

## Configuration

The existing `JWT_ACCESS_SECRET` is now enforced to contain at least 32 bytes.
Generate a random value locally, for example using `openssl rand -hex 32`, and
store it in your private environment or deployment secret store. The example
environment documents this variable with an empty value, not a shared secret.
The private `.env` was not changed. Startup rejects a missing or too-short key.
Changing the signing key invalidates existing access tokens.

The existing migration runner applies `0005_users.sql` on startup. Testing uses
a disposable database; the configured application database was not migrated
during this task. Existing entitlement-owner UUIDs are not rewritten or turned
into accounts. Linking legacy/provisioned records needs an explicit identity
migration or provisioning flow, not inferred ownership from an email.

## Scope still deferred

Email verification, password reset/change, refresh tokens, per-session revocation
and logout endpoints, MFA, and merchant staff management are not implemented.
Users log in again after access-token expiry. Client-side logout discards the
token but does not revoke it; disabling an account rejects its tokens on the
next protected request. Registration does not prove control of the email address.
Future money/merchant workflows must not treat an unverified email as verified.

## Tests

Validated on 2026-12-10: all 44 tests passed, including six new authentication
checks (five use real PostgreSQL HTTP contracts). Rust/Cargo 1.95.0 and
PostgreSQL 16.15. Existing health/config warnings remain. Full command:

```bash
TEST_DATABASE_URL='<disposable database URL>' CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --all-targets -- --include-ignored
```

For authentication alone:

```bash
export TEST_DATABASE_URL='postgresql://localhost/reworth_adapter_test'
CARGO_TARGET_DIR=/tmp/reworth-server-target cargo test --locked --offline --test auth_http -- --include-ignored
```

The database must be disposable and allow schema creation. Tests use isolated
schemas and drop them on success. Five HTTP contract tests mount the same auth
router used by the app, with real PostgreSQL, without the outer Redis middleware.
One additional test checks signing-key rejection and generated OpenAPI paths.
They cover registration/login/identity, stored hashes, duplicate races, disabled
and deleted accounts, generic credential errors, bounded input, forbidden extra
fields, missing/duplicate headers, and tampered/expired/mis-scoped tokens.

No dependencies were added for this step. Existing Argon2, jsonwebtoken, SQLx,
Axum and Utoipa dependencies are used.
