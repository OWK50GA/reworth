import { test } from "node:test";
import assert from "node:assert/strict";
import {
  seedDemo,
  transact,
  available,
  releaseExpired,
} from "../src/data/demo.ts";
const now = Date.UTC(2026, 11, 6);
test("partial purchase preserves value, quantities and idempotency", () => {
  const initial = seedDemo(now);
  const next = transact(
    initial,
    {
      type: "purchase",
      listingId: "studio-seven",
      quantity: 2,
      outcome: "success",
    },
    "buy",
    now,
  );
  assert.equal(next.assets[0].quantity, 2);
  assert.equal(next.listings[0].priceKobo, 1500000);
  assert.equal(next.assets[0].listing.priceKobo, 600000);
  assert.equal(
    transact(
      next,
      {
        type: "purchase",
        listingId: "studio-seven",
        quantity: 2,
        outcome: "success",
      },
      "buy",
      now,
    ),
    next,
  );
  assert.equal(initial.assets.length, 4);
});
test("failure and expired settlement never create assets", () => {
  for (const outcome of ["failed", "expired"] as const) {
    const next = transact(
      seedDemo(now),
      { type: "purchase", listingId: "studio-seven", quantity: 1, outcome },
      outcome,
      now,
    );
    assert.equal(next.assets.length, 4);
    assert.equal(next.activity[0].status, outcome);
  }
});
test("expiry during checkout and invalid quantities are rejected", () => {
  const s = seedDemo(now);
  assert.throws(() =>
    transact(
      s,
      {
        type: "purchase",
        listingId: "desk-days",
        quantity: 1,
        outcome: "success",
      },
      "x",
      s.listings[1].expiresAt,
    ),
  );
  for (const quantity of [0, -1, 1.5, 8])
    assert.throws(() =>
      transact(
        s,
        {
          type: "purchase",
          listingId: "studio-seven",
          quantity,
          outcome: "success",
        },
        "x",
        now,
      ),
    );
});
test("listing reserves units, price edit preserves reservation, cancellation releases them", () => {
  let s = seedDemo(now);
  s = transact(
    s,
    {
      type: "list",
      assetId: "seed-0",
      quantity: 5,
      priceKobo: 10000,
      expiresAt: now + 1000,
    },
    "sale",
    now,
  );
  assert.equal(available(s.assets[0]), 2);
  assert.throws(() =>
    transact(
      s,
      { type: "redeem", assetId: "seed-0", quantity: 3 },
      "redeem",
      now,
    ),
  );
  s = transact(
    s,
    { type: "price", saleId: "sale", priceKobo: 20000 },
    "edit",
    now,
  );
  assert.equal(s.sales[0].priceKobo, 20000);
  s = transact(s, { type: "cancel", saleId: "sale" }, "cancel", now);
  assert.equal(available(s.assets[0]), 7);
});
test("expiry releases reservation and redemption consumes only eligible units", () => {
  let s = transact(
    seedDemo(now),
    {
      type: "list",
      assetId: "seed-0",
      quantity: 7,
      priceKobo: 10000,
      expiresAt: now + 1000,
    },
    "sale",
    now,
  );
  s = releaseExpired(s, now + 1000);
  assert.equal(s.assets[0].reserved, 0);
  s = transact(
    s,
    { type: "redeem", assetId: "seed-0", quantity: 7 },
    "use",
    now,
  );
  assert.equal(s.assets[0].quantity, 0);
  assert.throws(() =>
    transact(
      s,
      { type: "redeem", assetId: "seed-0", quantity: 1 },
      "again",
      now,
    ),
  );
});
test("membership presentation retains validity and a ticket redeems once", () => {
  let s = seedDemo(now);
  const expiry = s.assets[3].listing.expiresAt;
  s = transact(
    s,
    { type: "redeem", assetId: "seed-3", quantity: 1 },
    "present",
    now,
  );
  assert.equal(s.assets[3].quantity, 1);
  assert.equal(s.assets[3].listing.expiresAt, expiry);
  s = transact(
    s,
    { type: "redeem", assetId: "seed-2", quantity: 1 },
    "ticket",
    now,
  );
  assert.throws(() =>
    transact(
      s,
      { type: "redeem", assetId: "seed-2", quantity: 1 },
      "ticket2",
      now,
    ),
  );
});
test("published offers mirror price edits, cannot be self-purchased, and disappear on cancellation", () => {
  let state = transact(
    seedDemo(now),
    {
      type: "list",
      assetId: "seed-0",
      quantity: 2,
      priceKobo: 500000,
      expiresAt: now + 10000,
    },
    "published",
    now,
  );
  assert.equal(state.listings[0].sellerAssetId, "seed-0");
  assert.throws(() =>
    transact(
      state,
      {
        type: "purchase",
        listingId: "published",
        quantity: 1,
        outcome: "success",
      },
      "self",
      now,
    ),
  );
  state = transact(
    state,
    { type: "price", saleId: "published", priceKobo: 450000 },
    "update",
    now,
  );
  assert.equal(state.listings[0].priceKobo, 450000);
  state = transact(
    state,
    { type: "cancel", saleId: "published" },
    "cancelled",
    now,
  );
  assert.equal(state.listings[0].status, "sold");
});
