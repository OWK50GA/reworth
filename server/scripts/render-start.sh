#!/usr/bin/env bash
set -Eeuo pipefail

# Render Start Command:
#   ./scripts/render-start.sh
#
# Render environment variables are the source of truth. The filesystem may be
# replaced on a restart, so the Fiber key must be supplied as a persistent
# Render secret in FIBER_SETTLEMENT_KEY. This script only materializes it into
# the file expected by the Rust process.

log() { printf '[render-start] %s\n' "$*"; }
fail() { printf '[render-start] ERROR: %s\n' "$*" >&2; exit 1; }

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
SERVER_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
SECRETS_DIR="${REWORTH_SECRETS_DIR:-$SERVER_DIR/.render-secrets}"
mkdir -p -- "$SECRETS_DIR"
chmod 700 -- "$SECRETS_DIR"

# Emit shell-safe exports for Render's DATABASE_URL/REDIS_URL variables.
export_url_parts() {
  local variable="$1"
  local value="${!variable:-}"
  [[ -z "$value" ]] && return 0

  local exports
  if ! exports="$(python3 - "$variable" "$value" <<'PY'
import os
import shlex
import sys
from urllib.parse import parse_qs, unquote, urlparse

name, raw = sys.argv[1:]
parsed = urlparse(raw)
if not parsed.hostname:
    raise SystemExit(f"{name} has no hostname")

host = parsed.hostname
port = parsed.port
user = unquote(parsed.username or "")
password = unquote(parsed.password or "")
database = parsed.path.lstrip("/")

def emit(key, value):
    if os.environ.get(key):
        return
    print(f"export {key}={shlex.quote(value)}")

if name == "DATABASE_URL":
    if not user or not database:
        raise SystemExit("DATABASE_URL must include a username and database name")
    emit("DATABASE_HOST", host)
    emit("DATABASE_PORT", str(port or 5432))
    emit("DATABASE_USER", user)
    emit("DATABASE_PASSWORD", password)
    emit("DATABASE_NAME", database)
    sslmode = parse_qs(parsed.query).get("sslmode", [""])[0].lower()
    if sslmode in {"require", "verify-ca", "verify-full"}:
        emit("DATABASE_SSL", "true")
elif name in {"REDIS_URL", "REDISS_URL"}:
    emit("REDIS_HOST", host)
    emit("REDIS_PORT", str(port or 6379))
    if password:
        emit("REDIS_PASSWORD", password)
    emit("REDIS_TLS", "true" if parsed.scheme.lower() == "rediss" or name == "REDISS_URL" else "false")
PY
  )"; then
    return 1
  fi
  eval "$exports"
}

export_url_parts DATABASE_URL || fail "could not parse DATABASE_URL"
if [[ -n "${REDIS_URL:-}" ]]; then
  export_url_parts REDIS_URL || fail "could not parse REDIS_URL"
elif [[ -n "${REDISS_URL:-}" ]]; then
  export_url_parts REDISS_URL || fail "could not parse REDISS_URL"
fi

require_env() {
  local name="$1"
  [[ -n "${!name:-}" ]] || fail "$name must be set"
}

require_env DATABASE_HOST
require_env DATABASE_USER
require_env DATABASE_NAME
require_env DATABASE_PASSWORD
require_env REDIS_HOST
require_env JWT_ACCESS_SECRET
[[ "${#JWT_ACCESS_SECRET}" -ge 32 ]] || fail "JWT_ACCESS_SECRET must contain at least 32 bytes"

FIBER_RPC_URL="${FIBER_RPC_URL:-http://127.0.0.1:8227}"
export FIBER_RPC_URL
FIBER_CURRENCY="${FIBER_CURRENCY:-Fibt}"
export FIBER_CURRENCY

# A stable key is mandatory. ALLOW_EPHEMERAL_FIBER_KEY is intentionally opt-in
# for disposable local environments and must not be enabled on Render.
FIBER_SETTLEMENT_KEY_FILE="${FIBER_SETTLEMENT_KEY_FILE:-$SECRETS_DIR/fiber_settlement_key}"
export FIBER_SETTLEMENT_KEY_FILE
mkdir -p -- "$(dirname -- "$FIBER_SETTLEMENT_KEY_FILE")"
chmod 700 -- "$(dirname -- "$FIBER_SETTLEMENT_KEY_FILE")"
fiber_key="${FIBER_SETTLEMENT_KEY:-}"
if [[ -n "$fiber_key" ]]; then
  [[ "$fiber_key" =~ ^[0-9a-fA-F]{64}$ ]] || fail "FIBER_SETTLEMENT_KEY must be exactly 64 hexadecimal characters"
  if [[ -f "$FIBER_SETTLEMENT_KEY_FILE" ]]; then
    existing="$(tr -d '[:space:]' < "$FIBER_SETTLEMENT_KEY_FILE")"
    [[ "$existing" == "$fiber_key" ]] || fail "FIBER_SETTLEMENT_KEY does not match the existing settlement key file"
  else
    umask 077
    temporary="${FIBER_SETTLEMENT_KEY_FILE}.tmp.$$"
    printf '%s\n' "$fiber_key" > "$temporary"
    chmod 600 "$temporary"
    mv -f -- "$temporary" "$FIBER_SETTLEMENT_KEY_FILE"
  fi
elif [[ -f "$FIBER_SETTLEMENT_KEY_FILE" ]]; then
  existing="$(tr -d '[:space:]' < "$FIBER_SETTLEMENT_KEY_FILE")"
  [[ "$existing" =~ ^[0-9a-fA-F]{64}$ ]] || fail "existing FIBER_SETTLEMENT_KEY_FILE is not a valid 32-byte hexadecimal key"
elif [[ "${ALLOW_EPHEMERAL_FIBER_KEY:-false}" == "true" ]]; then
  command -v openssl >/dev/null 2>&1 || fail "openssl is required to generate an ephemeral Fiber key"
  log "WARNING: generating an ephemeral Fiber key; outstanding payments will be unrecoverable after restart"
  umask 077
  openssl rand -hex 32 > "$FIBER_SETTLEMENT_KEY_FILE"
  chmod 600 "$FIBER_SETTLEMENT_KEY_FILE"
else
  fail "FIBER_SETTLEMENT_KEY must be set as a persistent Render secret"
fi

# Materialize an optional RPC bearer token without putting it in the process
# command line. FIBER_AUTH_TOKEN_FILE remains compatible with Config::from_env.
if [[ -n "${FIBER_AUTH_TOKEN:-}" ]]; then
  FIBER_AUTH_TOKEN_FILE="${FIBER_AUTH_TOKEN_FILE:-$SECRETS_DIR/fiber_auth_token}"
  export FIBER_AUTH_TOKEN_FILE
  umask 077
  printf '%s\n' "$FIBER_AUTH_TOKEN" > "$FIBER_AUTH_TOKEN_FILE"
  chmod 600 "$FIBER_AUTH_TOKEN_FILE"
fi

SERVER_BIN="${SERVER_BIN:-$SERVER_DIR/target/release/server}"
[[ -x "$SERVER_BIN" ]] || fail "server binary not found or not executable: $SERVER_BIN"
log "starting server"
exec "$SERVER_BIN"
