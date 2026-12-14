CREATE TABLE user_onboarding (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    status text NOT NULL DEFAULT 'not_started' CHECK (status IN ('not_started','in_progress','completed','skipped')),
    completed_at timestamptz,
    skipped_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (status = 'completed' OR completed_at IS NULL), CHECK (status <> 'completed' OR completed_at IS NOT NULL),
    CHECK (status = 'skipped' OR skipped_at IS NULL), CHECK (status <> 'skipped' OR skipped_at IS NOT NULL)
);
CREATE TABLE user_preferences (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    city text, timezone text, currency text,
    categories jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(categories) = 'array'),
    merchant_ids jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(merchant_ids) = 'array'),
    minimum_price text, maximum_price text,
    availability_alerts_enabled boolean NOT NULL DEFAULT true,
    push_alerts_enabled boolean NOT NULL DEFAULT false,
    email_alerts_enabled boolean NOT NULL DEFAULT false,
    quiet_hours_start text, quiet_hours_end text,
    created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (minimum_price IS NULL OR minimum_price ~ '^[0-9]+$'), CHECK (maximum_price IS NULL OR maximum_price ~ '^[0-9]+$'),
    CHECK ((quiet_hours_start IS NULL) = (quiet_hours_end IS NULL))
);
