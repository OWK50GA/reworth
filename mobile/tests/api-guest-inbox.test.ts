import assert from "node:assert/strict";
import { test } from "node:test";
import {
  createGuestSession,
  linkGuestSession,
  listOwnedPasses,
  createTrade,
  listNotifications,
  markNotificationRead,
  syncSavedNotifications,
  unsaveNotification,
} from "../src/data/api.ts";

const guestId = "051d1a95-94de-5ce6-b9a8-64d5f667af49";
const notification = {
  id: "249b2b12-bd8a-7346-7212-93ce8df86c0e",
  kind: "payment_required",
  title: "Payment required",
  body: "Complete checkout before the reservation expires.",
  data: { trade_id: guestId },
  read_at: null,
  saved: false,
  created_at: "2026-12-17T10:34:20.452698+00:00",
};

async function withFetch(handler: (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>, run: () => Promise<void>) {
  const previousFetch = globalThis.fetch;
  globalThis.fetch = handler;
  try { await run(); }
  finally { globalThis.fetch = previousFetch; }
}

function json(body: unknown, status = 200) {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

test("creates and links a guest session using separate guest and account credentials", async () => {
  const calls: Array<{ path: string; headers: Headers }> = [];
  await withFetch(async (input, init) => {
    calls.push({ path: new URL(String(input), "https://app.test").pathname, headers: new Headers(init?.headers) });
    return calls.length === 1
      ? json({ session_id: guestId, guest_session: "one-time-guest-secret", expires_at: "2026-12-24T10:34:20.452698+00:00" }, 201)
      : json({ session_id: guestId, migrated_notifications: 2 });
  }, async () => {
    const guest = await createGuestSession();
    assert.equal(guest.session_id, guestId);
    assert.equal(guest.guest_session, "one-time-guest-secret");
    const linked = await linkGuestSession("account-token", guest.guest_session);
    assert.equal(linked.migrated_notifications, 2);
  });
  assert.equal(calls[0]?.path, "/v1/guest/session");
  assert.equal(calls[1]?.path, "/v1/guest/session/link");
  assert.equal(calls[1]?.headers.get("authorization"), "Bearer account-token");
  assert.equal(calls[1]?.headers.get("x-guest-session"), "one-time-guest-secret");
});

test("uses the guest header for Pass and notification APIs and reconciles saved markers", async () => {
  const calls: Array<{ path: string; method: string; headers: Headers; body?: string }> = [];
  await withFetch(async (input, init) => {
    calls.push({ path: new URL(String(input), "https://app.test").pathname, method: init?.method ?? "GET", headers: new Headers(init?.headers), body: init?.body?.toString() });
    const path = calls[calls.length - 1]?.path;
    if (path === "/v1/me/entitlements") return json({ items: [{ id: guestId, status: "available", listing_id: null }], next_cursor: null });
    if (path === "/v1/me/notifications") return json({ items: [notification], next_cursor: null, unread_count: 1 });
    if (path.endsWith("/read")) return json({ ...notification, read_at: "2026-12-17T11:00:00.000Z" });
    if (path.endsWith("/sync")) return json({ saved: [{ ...notification, saved: true }], rejected_ids: [] });
    return json({ ...notification, saved: false });
  }, async () => {
    const credential = { guestSession: "one-time-guest-secret" } as const;
    assert.equal((await listOwnedPasses(credential)).items[0]?.id, guestId);
    assert.equal((await listNotifications(credential)).unread_count, 1);
    assert.ok((await markNotificationRead(credential, notification.id)).read_at);
    assert.equal((await syncSavedNotifications(credential, [notification.id])).saved[0]?.saved, true);
    assert.equal((await unsaveNotification(credential, notification.id)).saved, false);
  });
  assert.deepEqual(calls.map((call) => call.method), ["GET", "GET", "POST", "POST", "DELETE"]);
  assert.ok(calls.every((call) => call.headers.get("x-guest-session") === "one-time-guest-secret"));
  assert.ok(calls.every((call) => call.headers.get("authorization") === null));
  assert.equal(calls[2]?.path, `/v1/me/notifications/${notification.id}/read`);
  assert.equal(calls[3]?.body, JSON.stringify({ notification_ids: [notification.id] }));
  assert.equal(calls[4]?.path, `/v1/me/notifications/${notification.id}/saved`);
});

test("starts a guest trade with an idempotency key and no account authorization", async () => {
  const trade = {
    id: "4463989c-b278-dd84-fa61-ddc0987181a7",
    listing_id: guestId,
    entitlement_id: "999facc9-1fdf-dbcc-7bda-db9420f8f379",
    seller_id: "6eaa13c6-40bd-6863-033a-7974fc6a2c6e",
    buyer_id: "249b2b12-bd8a-7346-7212-93ce8df86c0e",
    amount_shannons: "2250000",
    asset: "CKB",
    status: "awaiting_payment",
    unresolved: false,
    cancellation_requested: false,
    reservation_expires_at: "2026-12-18T10:34:20.452698+00:00",
    payment_request: null,
    credential_id: null,
  };
  const previousFetch = globalThis.fetch;
  let requestInit: RequestInit | undefined;
  globalThis.fetch = async (_input, init) => {
    requestInit = init;
    return json(trade, 202);
  };
  try {
    const result = await createTrade({ guestSession: "one-time-guest-secret" }, "4463989c-b278-dd84-fa61-ddc0987181a7", {
      listing_id: guestId,
      expected_amount_shannons: "2250000",
    });
    assert.equal(result.id, trade.id);
    assert.equal(new Headers(requestInit?.headers).get("x-guest-session"), "one-time-guest-secret");
    assert.equal(new Headers(requestInit?.headers).get("authorization"), null);
    assert.equal(new Headers(requestInit?.headers).get("idempotency-key"), trade.id);
    assert.equal(requestInit?.body, JSON.stringify({ listing_id: guestId, expected_amount_shannons: "2250000" }));
  } finally {
    globalThis.fetch = previousFetch;
  }
});
