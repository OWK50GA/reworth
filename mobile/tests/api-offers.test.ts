import assert from "node:assert/strict";
import { test } from "node:test";
import { ApiError, getOffer, listOffers } from "../src/data/api.ts";

const id = "051d1a95-94de-5ce6-b9a8-64d5f667af49";
const sampleOffer = {
  id,
  entitlement_id: "999facc9-1fdf-dbcc-7bda-db9420f8f379",
  seller_id: "6eaa13c6-40bd-6863-033a-7974fc6a2c6e",
  amount_shannons: "2250000",
  asset: "CKB",
  share_url: `/offers/${id}`,
  metadata: {
    listing_id: id,
    version: 1,
    title: "Fitness Pass in Lagos",
    description: null,
    merchant_id: "b6970dcb-1605-8b1c-96f5-dc7f555ed3cf",
    merchant: null,
    city: "Lagos",
    currency: "NGN",
    categories: ["fitness"],
    redemption: null,
    restrictions: null,
    redemption_start_at: "2026-12-17T10:34:20.452698+00:00",
    redemption_end_at: "2027-02-14T10:34:20.452698+00:00",
    media: [{
      id: "4463989c-b278-dd84-fa61-ddc0987181a7",
      media_type: "image/svg+xml",
      url: "https://example.test/cover.svg",
      alt_text: "Fitness Pass cover",
      position: 0,
    }],
  },
  pass: { type: "unit_based", unit: "sessions", remaining: 7 },
  status: "available",
  listed_at: "2026-12-16T10:34:19.809385+00:00",
  expires_at: "2027-01-15T10:34:20.452651+00:00",
};

async function withResponse(body: unknown, run: () => Promise<void>) {
  const previousFetch = globalThis.fetch;
  globalThis.fetch = async () => new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  });
  try {
    await run();
  } finally {
    globalThis.fetch = previousFetch;
  }
}

test("parses the richer Offer response and ordered media from the listing endpoint", async () => {
  await withResponse({ items: [sampleOffer], next_cursor: id }, async () => {
    const page = await listOffers();
    assert.equal(page.items[0]?.metadata?.title, "Fitness Pass in Lagos");
    assert.deepEqual(page.items[0]?.metadata?.categories, ["fitness"]);
    assert.equal(page.items[0]?.metadata?.media[0]?.media_type, "image/svg+xml");
    assert.deepEqual(page.items[0]?.pass, { type: "unit_based", unit: "sessions", remaining: 7 });
    assert.equal(page.items[0]?.amount_shannons, "2250000");
    assert.equal(page.items[0]?.status, "available");
  });
});

test("parses the same Offer shape from the detail endpoint", async () => {
  await withResponse(sampleOffer, async () => {
    const offer = await getOffer(id);
    assert.equal(offer.id, id);
    assert.equal(offer.metadata?.city, "Lagos");
    assert.equal(offer.metadata?.redemption_start_at, "2026-12-17T10:34:20.452698+00:00");
  });
});

test("keeps legacy Offers usable when optional descriptive fields are absent", async () => {
  const { metadata: _metadata, pass: _pass, status: _status, listed_at: _listedAt, ...legacyOffer } = sampleOffer;
  await withResponse({ items: [legacyOffer], next_cursor: null }, async () => {
    const page = await listOffers();
    assert.equal(page.items[0]?.metadata, null);
    assert.equal(page.items[0]?.pass, null);
    assert.equal(page.items[0]?.status, "available");
    assert.equal(page.items[0]?.listed_at, null);
  });
});

test("rejects Offers with an invalid purchase amount", async () => {
  await withResponse({ items: [{ ...sampleOffer, amount_shannons: "not-money" }], next_cursor: null }, async () => {
    await assert.rejects(listOffers(), (error: unknown) => error instanceof ApiError && /invalid Offer/.test(error.message));
  });
});
