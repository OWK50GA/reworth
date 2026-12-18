import assert from "node:assert/strict";
import { test } from "node:test";
import { createMerchantOffer, type CreateMerchantOfferInput } from "../src/data/api.ts";

const id = "051d1a95-94de-5ce6-b9a8-64d5f667af49";
const input: CreateMerchantOfferInput = {
  title: "Seven gym sessions",
  description: "Seven sessions at Form Studio.",
  categories: ["fitness"],
  merchant: { name: "Form Studio", location: "Lekki Phase 1, Lagos" },
  city: "Lagos",
  currency: "NGN",
  unit: "sessions",
  remaining: 7,
  amount_shannons: "1000000",
  expires_at: "2027-01-28T00:00:00.000Z",
  redemption: "Present your Reworth Pass at reception.",
  restrictions: "Valid at the Lekki studio only.",
  redemption_start_at: null,
  redemption_end_at: null,
};
const offer = {
  id,
  entitlement_id: "999facc9-1fdf-dbcc-7bda-db9420f8f379",
  seller_id: "6eaa13c6-40bd-6863-033a-7974fc6a2c6e",
  amount_shannons: input.amount_shannons,
  asset: "CKB",
  share_url: `/offers/${id}`,
  metadata: {
    listing_id: id,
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
    redemption_start_at: null,
    redemption_end_at: null,
    media: [],
  },
  pass: { type: "unit_based", unit: input.unit, remaining: input.remaining },
  status: "available",
  listed_at: "2026-12-16T10:34:19.809385+00:00",
  expires_at: input.expires_at,
};

for (const status of [200, 201]) {
  test(`createMerchantOffer sends the full authenticated request and parses HTTP ${status}`, async () => {
    const previousFetch = globalThis.fetch;
    let requestUrl = "";
    let requestInit: RequestInit | undefined;
    globalThis.fetch = async (url, init) => {
      requestUrl = String(url);
      requestInit = init;
      return new Response(JSON.stringify(offer), { status, headers: { "Content-Type": "application/json" } });
    };
    try {
      const result = await createMerchantOffer("seller-token", id, input);
      assert.equal(new URL(requestUrl, "https://app.test").pathname, "/v1/merchant/offers");
      assert.equal(requestInit?.method, "POST");
      const headers = new Headers(requestInit?.headers);
      assert.equal(headers.get("authorization"), "Bearer seller-token");
      assert.equal(headers.get("idempotency-key"), id);
      assert.equal(headers.get("content-type"), "application/json");
      assert.deepEqual(JSON.parse(String(requestInit?.body)), input);
      assert.equal(result.id, id);
      assert.equal(result.metadata?.merchant?.verified, false);
      assert.equal(result.pass?.remaining, 7);
    } finally {
      globalThis.fetch = previousFetch;
    }
  });
}
