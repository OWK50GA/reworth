-- Consumer-facing Offer metadata and the MVP unit-based Pass descriptor.
-- Settlement identity remains in listings and entitlements; these fields only
-- describe what the buyer sees and the current usage count.
ALTER TABLE offer_metadata_versions
    ADD COLUMN description text,
    ADD COLUMN merchant jsonb,
    ADD COLUMN redemption_instructions text,
    ADD COLUMN restrictions text;

ALTER TABLE offer_metadata_versions
    ADD CONSTRAINT offer_metadata_merchant_object
        CHECK (merchant IS NULL OR jsonb_typeof(merchant) = 'object');

ALTER TABLE entitlements
    ADD COLUMN unit text NOT NULL DEFAULT 'unit',
    ADD COLUMN remaining_units bigint NOT NULL DEFAULT 1;

ALTER TABLE entitlements
    ADD CONSTRAINT entitlement_unit_nonempty
        CHECK (char_length(btrim(unit)) BETWEEN 1 AND 64),
    ADD CONSTRAINT entitlement_remaining_units_nonnegative
        CHECK (remaining_units >= 0);

-- Existing records represent one transferable unit in the current MVP. A
-- completed or redeemed record has already consumed that unit.
UPDATE entitlements
SET remaining_units = 0
WHERE status IN ('sold', 'redeemed');
