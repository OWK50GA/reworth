import assert from "node:assert/strict";
import { test } from "node:test";
import type { Offer } from "../src/data/api.ts";
import {
  buildMerchantOfferInput,
  emptyMerchantOfferForm,
  isPendingMerchantOffer,
  matchesMerchantOffer,
  merchantOfferPendingKey,
  parseRfc3339,
  type PendingMerchantOffer,
} from "../src/data/merchant-offer.ts";

const accountId = "6eaa13c6-40bd-6863-033a-7974fc6a2c6e";
const key = "051d1a95-94de-5ce6-b9a8-64d5f667af49";
const now = Date.UTC(2026, 11, 18, 12);
const form = {
  ...emptyMerchantOfferForm,
  title: "  Seven gym sessions ",
  description: "  Seven sessions at Form Studio.  ",
  merchantName: " Form Studio ",
  merchantLocation: " Lekki Phase 1 ",
  city: " Lagos ",
  categories: "fitness, wellness, FITNESS,, ",
  unit: " sessions ",
  remaining: "7",
  price: "0.25",
  redemption: " Present your Pass at reception. ",
  restrictions: " Lekki only. ",
  redemptionStartAt: "2027-01-28T09:00:00+01:00",
  redemptionEndAt: "2027-01-28T17:00:00+01:00",
};

function pending(): PendingMerchantOffer {
  return {
    version: 1,
    accountId,
    apiOrigin: "https://api.example.test",
    key,
    attempted: true,
    input: buildMerchantOfferInput(form, now),
  };
}

function offer(record: PendingMerchantOffer): Offer {
  const input = record.input;
  return {
    id: key,
    entitlement_id: "999facc9-1fdf-dbcc-7bda-db9420f8f379",
    seller_id: accountId,
    amount_shannons: input.amount_shannons,
    asset: "CKB",
    share_url: `/offers/${key}`,
    metadata: {
      listing_id: key,
      version: 1,
      title: input.title,
      description: input.description,
      merchant_id: null,
      merchant: { name: input.merchant.name, location: input.merchant.location, verified: false },
      city: input.city,
      currency: input.currency,
      categories: input.categories,
      redemption: input.redemption,
      restrictions: input.restrictions,
      redemption_start_at: input.redemption_start_at,
      redemption_end_at: input.redemption_end_at,
      media: [],
    },
    pass: { type: "unit_based", unit: input.unit, remaining: input.remaining },
    status: "available",
    listed_at: new Date(now).toISOString(),
    expires_at: input.expires_at,
  };
}

test("normalizes merchant Offer details and converts CKB without floating point", () => {
  const input = buildMerchantOfferInput(form, now);
  assert.equal(input.title, "Seven gym sessions");
  assert.equal(input.amount_shannons, "25000000");
  assert.deepEqual(input.categories, ["fitness", "wellness"]);
  assert.equal(input.redemption_start_at, "2027-01-28T08:00:00.000Z");
  assert.equal(input.expires_at, "2026-12-25T12:00:00.000Z");
});

test("rejects invalid dates, missing timezones, reversed windows, and excess quantity", () => {
  assert.equal(parseRfc3339("2027-02-29T09:00:00Z"), null);
  assert.equal(parseRfc3339("2028-02-29T09:00:00Z"), "2028-02-29T09:00:00.000Z");
  assert.equal(parseRfc3339("2027-01-28T09:00:00"), null);
  assert.throws(() => buildMerchantOfferInput({ ...form, redemptionStartAt: "2027-01-29T09:00:00Z" }, now), /end must be/);
  assert.throws(() => buildMerchantOfferInput({ ...form, remaining: "9007199254740992" }, now), /whole number/);
});

test("validates positive prices and required business fields", () => {
  assert.throws(() => buildMerchantOfferInput({ ...form, price: "0" }, now), /price greater than zero/);
  assert.throws(() => buildMerchantOfferInput({ ...form, price: "1.000000001" }, now), /price greater than zero/);
  assert.throws(() => buildMerchantOfferInput({ ...form, merchantName: " " }, now), /Merchant name/);
  assert.throws(() => buildMerchantOfferInput({ ...form, currency: "N1N" }, now), /three-letter code/);
});

test("pending requests are scoped to account and API origin and validate before retry", () => {
  const saved = pending();
  assert.equal(merchantOfferPendingKey(saved.apiOrigin, accountId), `reworth.pending-merchant-offer.v1:${encodeURIComponent(saved.apiOrigin)}:${accountId}`);
  assert.equal(isPendingMerchantOffer(saved, saved.apiOrigin, accountId), true);
  assert.equal(isPendingMerchantOffer(saved, "https://other.example.test", accountId), false);
  assert.equal(isPendingMerchantOffer(saved, saved.apiOrigin, "other-account"), false);
  assert.equal(isPendingMerchantOffer({ ...saved, key: "00000000-0000-0000-0000-000000000000" }, saved.apiOrigin, accountId), false);
  assert.equal(isPendingMerchantOffer({ ...saved, input: { ...saved.input, remaining: 0 } }, saved.apiOrigin, accountId), false);
});

test("only accepts a published Offer that matches every saved detail", () => {
  const saved = pending();
  assert.equal(matchesMerchantOffer(offer(saved), saved, accountId), true);
  assert.equal(matchesMerchantOffer({ ...offer(saved), seller_id: "another-seller" }, saved, accountId), false);
  assert.equal(matchesMerchantOffer({ ...offer(saved), metadata: { ...offer(saved).metadata!, title: "Changed title" } }, saved, accountId), false);
});
