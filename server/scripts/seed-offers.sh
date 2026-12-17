#!/usr/bin/env bash
set -euo pipefail

# Seed disposable/staging marketplace inventory for frontend development.
# Never run against production unless explicitly overridden.
: "${SEED_COUNT:=12}"
: "${NODE_ENV:=staging}"
: "${SEED_MEDIA:=true}"
: "${MEDIA_OBJECT_PREFIX:=offers}"

if ! [[ "$SEED_COUNT" =~ ^[0-9]+$ ]]; then
  echo "SEED_COUNT must be an integer between 1 and 100" >&2
  exit 2
fi
SEED_COUNT=$((10#$SEED_COUNT))
if (( SEED_COUNT < 1 || SEED_COUNT > 100 )); then
  echo "SEED_COUNT must be between 1 and 100" >&2
  exit 2
fi

if [[ "$SEED_MEDIA" != "true" && "$SEED_MEDIA" != "false" ]]; then
  echo "SEED_MEDIA must be true or false" >&2
  exit 2
fi
if ! [[ "$MEDIA_OBJECT_PREFIX" =~ ^[A-Za-z0-9._/-]+$ ]] || [[ "$MEDIA_OBJECT_PREFIX" == /* ]]; then
  echo "MEDIA_OBJECT_PREFIX contains unsupported characters" >&2
  exit 2
fi
while [[ "$MEDIA_OBJECT_PREFIX" == */ ]]; do
  MEDIA_OBJECT_PREFIX="${MEDIA_OBJECT_PREFIX%/}"
done
if [[ -z "$MEDIA_OBJECT_PREFIX" ]]; then
  echo "MEDIA_OBJECT_PREFIX must contain at least one path segment" >&2
  exit 2
fi
IFS='/' read -r -a media_prefix_segments <<< "$MEDIA_OBJECT_PREFIX"
for segment in "${media_prefix_segments[@]}"; do
  if [[ -z "$segment" || "$segment" == "." || "$segment" == ".." ]]; then
    echo "MEDIA_OBJECT_PREFIX contains an empty or dot path segment" >&2
    exit 2
  fi
done

if [[ "$NODE_ENV" == "production" && "${ALLOW_PRODUCTION_SEED:-}" != "true" ]]; then
  echo "Refusing to seed NODE_ENV=production. Set ALLOW_PRODUCTION_SEED=true only if this is intentional." >&2
  exit 2
fi

if [[ -n "${DATABASE_URL:-}" ]]; then
  PSQL_TARGET=("$DATABASE_URL")
else
  : "${DATABASE_HOST:?Set DATABASE_URL or DATABASE_HOST}"
  : "${DATABASE_PORT:=5432}"
  : "${DATABASE_USER:?Set DATABASE_URL or DATABASE_USER}"
  : "${DATABASE_PASSWORD:?Set DATABASE_URL or DATABASE_PASSWORD}"
  : "${DATABASE_NAME:?Set DATABASE_URL or DATABASE_NAME}"
  export PGHOST="$DATABASE_HOST"
  export PGPORT="$DATABASE_PORT"
  export PGUSER="$DATABASE_USER"
  export PGPASSWORD="$DATABASE_PASSWORD"
  export PGDATABASE="$DATABASE_NAME"
  if [[ "${DATABASE_SSL:-false}" == "true" ]]; then
    export PGSSLMODE="verify-full"
    if [[ -n "${DATABASE_CA_CERT_FILE:-}" ]]; then
      export PGSSLROOTCERT="$DATABASE_CA_CERT_FILE"
    fi
  fi
  PSQL_TARGET=()
fi

command -v psql >/dev/null 2>&1 || { echo "psql is required" >&2; exit 127; }

schema_ready=$(psql "${PSQL_TARGET[@]}" -Atqc "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='entitlements' AND column_name='unit') AND EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='entitlements' AND column_name='remaining_units') AND to_regclass(current_schema() || '.offer_media') IS NOT NULL")
if [[ "$schema_ready" != "t" ]]; then
  cat >&2 <<'MESSAGE'
The database is missing the Offer contract migrations (0017_offer_contract and/or 0018_offer_media).
Apply the migrations before seeding, then rerun this script. From the repository root:

  cd server
  DATABASE_URL='postgresql://…' sqlx migrate run --source src/db/migrations

The normal server startup also applies these migrations; redeploy/restart the current server first if it is running an older build.
MESSAGE
  exit 2
fi

if [[ "$SEED_MEDIA" == "true" ]]; then
  command -v aws >/dev/null 2>&1 || {
    echo "aws CLI is required when SEED_MEDIA=true" >&2
    exit 127
  }
  : "${MEDIA_BUCKET:?Set MEDIA_BUCKET to the Neon public-read bucket name}"
  : "${AWS_ENDPOINT_URL_S3:?Set AWS_ENDPOINT_URL_S3 to the Neon branch storage endpoint}"
  : "${AWS_ACCESS_KEY_ID:?Set AWS_ACCESS_KEY_ID to the Neon storage credential ID}"
  : "${AWS_SECRET_ACCESS_KEY:?Set AWS_SECRET_ACCESS_KEY to the Neon storage secret}"
  : "${AWS_REGION:?Set AWS_REGION to the Neon storage region}"
  MEDIA_PUBLIC_BASE_URL="${MEDIA_PUBLIC_BASE_URL:-${AWS_ENDPOINT_URL_S3%/}/${MEDIA_BUCKET}}"
  upload_dir=$(mktemp -d)
  trap 'rm -rf "$upload_dir"' EXIT
  categories=(fitness events coworking travel)
  cities=(Lagos Abuja Ibadan 'Port Harcourt')
  for ((i = 1; i <= SEED_COUNT; i++)); do
    listing_hash=$(printf 'reworth-staging-seed-listing-%s' "$i" | md5sum | cut -c1-32)
    listing_uuid="${listing_hash:0:8}-${listing_hash:8:4}-${listing_hash:12:4}-${listing_hash:16:4}-${listing_hash:20:12}"
    category="${categories[$(((i - 1) % 4))]}"
    city="${cities[$(((i - 1) % 4))]}"
    object_key="${MEDIA_OBJECT_PREFIX}/${listing_uuid}/cover.svg"
    image_path="${upload_dir}/${i}.svg"
    cat > "$image_path" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800">
  <rect width="1200" height="800" fill="#172554"/>
  <circle cx="980" cy="120" r="260" fill="#2563eb" opacity="0.65"/>
  <circle cx="170" cy="700" r="300" fill="#14b8a6" opacity="0.4"/>
  <text x="80" y="330" fill="white" font-family="sans-serif" font-size="72" font-weight="700">Reworth ${category^} Pass</text>
  <text x="80" y="420" fill="#bfdbfe" font-family="sans-serif" font-size="42">${city}</text>
  <text x="80" y="690" fill="#dbeafe" font-family="sans-serif" font-size="30">Staging image</text>
</svg>
SVG
    AWS_S3_ADDRESSING_STYLE=path aws s3 cp "$image_path" "s3://${MEDIA_BUCKET}/${object_key}" \
      --endpoint-url "$AWS_ENDPOINT_URL_S3" \
      --region "$AWS_REGION" \
      --content-type "image/svg+xml" \
      --cache-control "public,max-age=3600" \
      >/dev/null
  done
  echo "Uploaded ${SEED_COUNT} staging images to ${MEDIA_PUBLIC_BASE_URL}" >&2
fi

psql "${PSQL_TARGET[@]}" -v ON_ERROR_STOP=1 <<SQL
BEGIN;
CREATE TEMP TABLE seed_context (seller_id uuid NOT NULL) ON COMMIT DROP;

DO \$seed\$
DECLARE
    seller uuid;
    entitlement uuid;
    listing uuid;
    merchant uuid;
    i integer;
    amount numeric;
    cities text[] := ARRAY['Lagos', 'Abuja', 'Ibadan', 'Port Harcourt'];
    categories text[] := ARRAY['fitness', 'events', 'coworking', 'travel'];
    city text;
    category text;
    media_key text;
BEGIN
    SELECT id INTO seller FROM users WHERE email = 'frontend-seed-seller@reworth.local';
    IF seller IS NULL THEN
        seller := md5('reworth-staging-seed-seller')::uuid;
        INSERT INTO users (id, email, password_hash, enabled)
        VALUES (seller, 'frontend-seed-seller@reworth.local', 'seed-account-not-for-login', true)
        ON CONFLICT (email) DO NOTHING;
        SELECT id INTO seller FROM users WHERE email = 'frontend-seed-seller@reworth.local';
    END IF;
    INSERT INTO seed_context (seller_id) VALUES (seller);

   FOR i IN 1..(${SEED_COUNT}) LOOP
        entitlement := md5('reworth-staging-seed-entitlement-' || i)::uuid;
        listing := md5('reworth-staging-seed-listing-' || i)::uuid;
        merchant := md5('reworth-staging-seed-merchant-' || ((i - 1) % 4 + 1))::uuid;
        city := cities[((i - 1) % array_length(cities, 1)) + 1];
        category := categories[((i - 1) % array_length(categories, 1)) + 1];
        amount := (1000000 + (i * 250000))::numeric;

        INSERT INTO entitlements (id, owner_id, status, reservation_id, unit, remaining_units)
        VALUES (entitlement, seller, 'available', NULL, 'sessions', 7)
        ON CONFLICT (id) DO UPDATE
        SET unit = EXCLUDED.unit,
            remaining_units = CASE
                WHEN entitlements.status = 'available' THEN EXCLUDED.remaining_units
                ELSE entitlements.remaining_units
            END;

        INSERT INTO credentials (id, entitlement_id, owner_id, active)
        SELECT md5('reworth-staging-seed-credential-' || i)::uuid, entitlement, seller, true
        WHERE NOT EXISTS (
            SELECT 1 FROM credentials AS existing_credential
            WHERE existing_credential.entitlement_id = entitlement
              AND existing_credential.active
        )
        ON CONFLICT (id) DO NOTHING;

        INSERT INTO listings (id, entitlement_id, seller_id, amount_shannons, expires_at, status)
        VALUES (listing, entitlement, seller, amount, clock_timestamp() + interval '30 days', 'active')
        ON CONFLICT (id) DO NOTHING;

        INSERT INTO offer_metadata_versions (
            listing_id, version, title, description, merchant_id, merchant, city,
            currency, categories, redemption_instructions, restrictions,
            redemption_start_at, redemption_end_at
        ) VALUES (
            listing, 1,
            initcap(category) || ' Pass in ' || city,
            'Seven remaining gym-style sessions or credits for the seeded demo.',
            merchant,
            jsonb_build_object(
                'id', merchant,
                'name', initcap(category) || ' Demo Partner',
                'location', city,
                'verified', false
            ),
            city, 'NGN', jsonb_build_array(category),
            'Present your Reworth Pass at the partner location.',
            'Seed data for frontend staging only.',
            clock_timestamp() + interval '1 day',
            clock_timestamp() + interval '60 days'
        )
        ON CONFLICT (listing_id, version) DO NOTHING;

        IF '${SEED_MEDIA}' = 'true' THEN
            media_key := '${MEDIA_OBJECT_PREFIX}/' || listing || '/cover.svg';
            INSERT INTO offer_media (
                id, listing_id, metadata_version, object_key, media_type,
                alt_text, position
            ) VALUES (
                md5('reworth-staging-seed-media-' || i)::uuid,
                listing, 1, media_key, 'image/svg+xml',
                initcap(category) || ' Pass cover', 0
            )
            ON CONFLICT (id) DO UPDATE
            SET object_key = EXCLUDED.object_key,
                media_type = EXCLUDED.media_type,
                alt_text = EXCLUDED.alt_text,
                position = EXCLUDED.position;
        END IF;
    END LOOP;
END
\$seed\$;

SELECT
    l.id AS listing_id,
    l.amount_shannons::text,
    l.expires_at,
    m.title,
    m.city,
    m.currency,
    m.categories
FROM listings l
JOIN offer_metadata_versions m
  ON m.listing_id = l.id AND m.version = 1
JOIN seed_context s ON s.seller_id = l.seller_id
WHERE l.status = 'active'
ORDER BY l.id;
COMMIT;
SQL
