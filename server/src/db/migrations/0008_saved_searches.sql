CREATE TABLE saved_searches (
    id uuid PRIMARY KEY, user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name text, city text, currency text,
    categories jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(categories) = 'array'),
    merchant_ids jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(merchant_ids) = 'array'),
    minimum_price text, maximum_price text,
    availability_only boolean NOT NULL DEFAULT true, enabled boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (name IS NULL OR char_length(name) BETWEEN 1 AND 100),
    CHECK (minimum_price IS NULL OR minimum_price ~ '^[0-9]+$'), CHECK (maximum_price IS NULL OR maximum_price ~ '^[0-9]+$')
);
CREATE INDEX saved_searches_user_enabled_idx ON saved_searches (user_id, enabled, created_at);
ls