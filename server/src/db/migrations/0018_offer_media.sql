-- Media belongs to a specific descriptive Offer revision. The object itself
-- lives in configured storage; this table stores only its controlled key and
-- presentation metadata.
CREATE TABLE offer_media (
    id uuid PRIMARY KEY,
    listing_id uuid NOT NULL,
    metadata_version integer NOT NULL,
    object_key text NOT NULL,
    media_type text NOT NULL,
    alt_text text,
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (listing_id, metadata_version)
        REFERENCES offer_metadata_versions(listing_id, version)
        ON DELETE CASCADE,
    CHECK (char_length(btrim(object_key)) BETWEEN 1 AND 1024),
    CHECK (char_length(btrim(media_type)) BETWEEN 1 AND 128),
    CHECK (position >= 0),
    UNIQUE (listing_id, metadata_version, object_key)
);

CREATE INDEX offer_media_revision_idx
    ON offer_media (listing_id, metadata_version, position, id);
