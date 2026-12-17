import assert from "node:assert/strict";
import { test } from "node:test";
import type { Offer } from "../src/data/api.ts";
import { filterOffers, type OfferFilters } from "../src/data/offer-filters.ts";

const now = Date.parse("2026-12-17T12:00:00Z");
function offer(overrides: Partial<Offer> = {}): Offer {
  const id = overrides.id ?? "a";
  return {
    id, entitlement_id: "entitlement", seller_id: "seller", amount_shannons: "150000000", asset: "CKB",
    share_url: `/offers/${id}`,
    metadata: {
      listing_id: id, version: 1, title: "Fitness Pass", description: null,
      merchant_id: null, merchant: { name: "Form Studio", location: "Lekki", verified: null },
      city: "Lagos", currency: "NGN", categories: ["fitness"], redemption: null,
      restrictions: null, redemption_start_at: null, redemption_end_at: null, media: [],
    },
    pass: null, status: "available", listed_at: "2026-12-17T10:00:00Z",
    expires_at: "2026-12-18T12:00:00Z", ...overrides,
  };
}
const defaults: OfferFilters = { search: "", category: "", city: "", sort: "newest" };

test("searches title, merchant, city, and category without case sensitivity", () => {
  const offers = [offer({ id: "a" }), offer({ id: "b", metadata: { ...offer().metadata!, title: "Cowork Pass", city: "Abuja", merchant: { name: "Nook House", location: "Abuja", verified: null }, categories: ["workspace"] } })];
  assert.deepEqual(filterOffers(offers, { ...defaults, search: "FORM" }, now).map((item) => item.id), ["a"]);
  assert.deepEqual(filterOffers(offers, { ...defaults, search: "ABUJA" }, now).map((item) => item.id), ["b"]);
  assert.deepEqual(filterOffers(offers, { ...defaults, search: "WORKSPACE" }, now).map((item) => item.id), ["b"]);
});

test("combines category, city, max CKB price, and minimum expiry time", () => {
  const matches = offer({ id: "match", amount_shannons: "200000000" });
  const tooExpensive = offer({ id: "expensive", amount_shannons: "200000001" });
  const tooSoon = offer({ id: "soon", expires_at: "2026-12-17T16:00:00Z" });
  const wrongCity = offer({ id: "city", metadata: { ...offer().metadata!, city: "Abuja" } });
  const result = filterOffers([matches, tooExpensive, tooSoon, wrongCity], {
    ...defaults, category: "FITNESS", city: "lagos", maximumPriceShannons: "200000000", minimumValidityHours: 5,
  }, now);
  assert.deepEqual(result.map((item) => item.id), ["match"]);
});

test("sorts exact Shannon amounts, expiry, and listing time", () => {
  const items = [
    offer({ id: "large", amount_shannons: "9007199254740993", expires_at: "2026-12-20T12:00:00Z", listed_at: "2026-12-17T09:00:00Z" }),
    offer({ id: "small", amount_shannons: "9007199254740992", expires_at: "2026-12-19T12:00:00Z", listed_at: "2026-12-17T11:00:00Z" }),
  ];
  assert.deepEqual(filterOffers(items, { ...defaults, sort: "lowest_price" }, now).map((item) => item.id), ["small", "large"]);
  assert.deepEqual(filterOffers(items, { ...defaults, sort: "nearest_expiry" }, now).map((item) => item.id), ["small", "large"]);
  assert.deepEqual(filterOffers(items, defaults, now).map((item) => item.id), ["small", "large"]);
});

test("excludes expired and unavailable Offers and handles missing metadata", () => {
  const result = filterOffers([
    offer({ id: "available", metadata: null }),
    offer({ id: "expired", expires_at: "2026-12-17T11:59:59Z" }),
    offer({ id: "sold", status: "sold" }),
  ], { ...defaults, search: "fitness" }, now);
  assert.deepEqual(result, []);
  assert.deepEqual(filterOffers([offer({ id: "available", metadata: null })], defaults, now).map((item) => item.id), ["available"]);
});
