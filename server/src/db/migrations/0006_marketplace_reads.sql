CREATE INDEX entitlements_owner_page ON entitlements(owner_id,id);
CREATE INDEX active_listings_page ON listings(id) WHERE status='active';
