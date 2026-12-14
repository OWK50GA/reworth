-- Versioned, searchable metadata is separate from settlement-critical listings.
-- A listing can keep its payment/ownership identity while its descriptive
-- metadata is revised by publishing the next version.
CREATE TABLE offer_metadata_versions (
    listing_id uuid NOT NULL REFERENCES listings(id) ON DELETE CASCADE,
    version integer NOT NULL CHECK (version > 0),
    title text,
    merchant_id uuid,
    city text,
    currency text,
    categories jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(categories) = 'array'),
    redemption_start_at timestamptz,
    redemption_end_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (listing_id, version),
    CHECK (redemption_end_at IS NULL OR redemption_start_at IS NULL OR redemption_end_at >= redemption_start_at),
    CHECK (currency IS NULL OR currency ~ '^[A-Z]{3}$')
);
CREATE INDEX offer_metadata_latest_idx ON offer_metadata_versions (listing_id, version DESC);
ALTER TABLE saved_searches ADD COLUMN intended_redemption_at timestamptz;
