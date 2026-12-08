import assert from "node:assert/strict";
import { test } from "node:test";
import {
  canPurchase,
  createDemoListings,
  entitlementLabel,
  expiryLabel,
  filterListings,
  getListing,
  getListings,
  money,
  savings,
} from "../src/data/marketplace.ts";
const now = Date.UTC(2026, 11, 6);
const listings = createDemoListings(now);
const listing = listings[0];
test("prices use kobo and savings compare the remaining package value", () => {
  assert.match(money(2100000), /21,000/);
  assert.ok(money(2100000).includes("₦"));
  assert.deepEqual(savings(listing), { amount: 1400000, percent: 40 });
  assert.deepEqual(savings({ ...listing, originalKobo: 0 }), {
    amount: 0,
    percent: 0,
  });
});
test("purchase eligibility expires exactly at the boundary and blocks sold offers", () => {
  assert.equal(canPurchase(listing, listing.expiresAt - 1), true);
  assert.equal(canPurchase(listing, listing.expiresAt), false);
  assert.equal(canPurchase(listing, listing.expiresAt + 1), false);
  assert.equal(canPurchase({ ...listing, status: "sold" }, now), false);
});
test("expiry labels never display zero remaining before expiry", () => {
  assert.equal(expiryLabel(now, now), "Expired");
  assert.equal(expiryLabel(now + 1, now), "1 min left");
  assert.equal(expiryLabel(now + 3_600_000, now), "1 hours left");
  assert.equal(expiryLabel(now + 49 * 3_600_000, now), "3 days left");
});
test("search combines merchant, product and category without case or whitespace issues", () => {
  assert.equal(filterListings(listings, "  FORM  ", "All")[0].id, listing.id);
  assert.equal(filterListings(listings, "Lagos", "All").length, 4);
  assert.equal(filterListings(listings, "", "Workspace").length, 1);
  assert.equal(filterListings(listings, "Form", "Events").length, 0);
  assert.equal(filterListings(listings, "not-a-product", "All").length, 0);
});
test("each consumption model explains the purchased entitlement", () => {
  assert.equal(entitlementLabel(listing, now), "7 sessions");
  assert.equal(entitlementLabel(listings[2], now), "1 admission");
  assert.equal(entitlementLabel(listings[3], now), "21 days of access");
  assert.equal(
    entitlementLabel(listings[3], listings[3].expiresAt + 1),
    "0 days of access",
  );
});
test("mock data has unique IDs, integer money and all three product types", () => {
  assert.equal(new Set(listings.map((l) => l.id)).size, listings.length);
  assert.equal(new Set(listings.map((l) => l.entitlement.type)).size, 3);
  for (const l of listings) {
    assert.ok(Number.isSafeInteger(l.priceKobo) && l.priceKobo > 0);
    assert.ok(
      Number.isSafeInteger(l.originalKobo) && l.originalKobo >= l.priceKobo,
    );
    assert.ok(l.expiresAt > now);
  }
});
test("mock service exposes empty, error and missing-listing states", async () => {
  assert.deepEqual(await getListings("empty"), []);
  await assert.rejects(getListings("error"), /could not be loaded/);
  assert.equal(await getListing("not-real"), undefined);
});
