import assert from "node:assert/strict";
import { test } from "node:test";
import { ApiError, redeemPass } from "../src/data/api.ts";

const passId = "999facc9-1fdf-dbcc-7bda-db9420f8f379";
const redeemedPass = { id: passId, status: "redeemed", listing_id: null };

test("redeemPass sends an authenticated bodyless POST and parses the redeemed Pass", async () => {
  const previousFetch = globalThis.fetch;
  let requestUrl = "";
  let requestInit: RequestInit | undefined;
  globalThis.fetch = async (input, init) => {
    requestUrl = String(input);
    requestInit = init;
    return new Response(JSON.stringify(redeemedPass), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    });
  };
  try {
    const result = await redeemPass({ token: "owner-token" }, passId);
    assert.equal(new URL(requestUrl, "https://app.test").pathname, `/v1/entitlements/${passId}/redeem`);
    assert.equal(requestInit?.method, "POST");
    assert.equal(new Headers(requestInit?.headers).get("authorization"), "Bearer owner-token");
    assert.equal(requestInit?.body, undefined);
    assert.deepEqual(result, redeemedPass);
  } finally {
    globalThis.fetch = previousFetch;
  }
});

test("redeemPass preserves the API's 409 conflict for duplicate redemption", async () => {
  const previousFetch = globalThis.fetch;
  globalThis.fetch = async () => new Response(JSON.stringify({ message: "Pass already redeemed." }), {
    status: 409,
    headers: { "Content-Type": "application/json" },
  });
  try {
    await assert.rejects(redeemPass({ token: "owner-token" }, passId), (error: unknown) =>
      error instanceof ApiError && error.status === 409 && error.message === "Pass already redeemed.",
    );
  } finally {
    globalThis.fetch = previousFetch;
  }
});
